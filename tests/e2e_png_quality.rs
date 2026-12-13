//! Exercise the PNG quality defaults through the CLI and the native HTTP server.
#![cfg(feature = "cli")]

use std::{fs, process::Command};

const JOB: &str = "^XA^FO8,8^A0N,36,32^FDAb8^FS^FO8,56^GC40,4^FS^XZ";

fn check_png(bytes: &[u8], expect_gray: bool) {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .unwrap()
        .to_luma8();
    assert_eq!(image.dimensions(), (192, 112));
    assert!(image.contains(&0) && image.contains(&255));
    assert_eq!(image.iter().any(|&v| v != 0 && v != 255), expect_gray);
}

#[test]
fn convert_and_template_share_png_quality_switches_and_keep_pdf_defaults() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("job.zpl"), JOB).unwrap();
    fs::write(
        dir.join("job.tpl.zpl"),
        "^XA\n^FXLabelize field text^FS\n^FO8,8^A0N,36,32^FH^FD{{name}}^FS\n^FO8,56^GC40,4^FS\n^XZ\n",
    )
    .unwrap();
    fs::write(dir.join("data.json"), r#"{"name":"Ab8"}"#).unwrap();

    for command in [
        &["convert", "job.zpl"][..],
        &["template", "render", "job.tpl.zpl", "--data", "data.json"],
    ] {
        let run = |file: &str, flags: &[&str]| {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_labelize"));
            cmd.current_dir(dir)
                .args(command)
                .args(["--width", "24", "--height", "14", "-o", file])
                .args(flags);
            if command[0] == "convert" && file.ends_with(".pdf") {
                cmd.args(["--type", "pdf"]);
            }
            cmd.output().unwrap()
        };
        let render = |file: &str, flags: &[&str]| {
            let result = run(file, flags);
            assert!(
                result.status.success(),
                "{command:?} {flags:?}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            fs::read(dir.join(file)).unwrap()
        };
        let preview = render("out.png", &[]);
        check_png(&preview, true);
        assert!(preview == render("out.png", &["--antialias"]));
        let bitonal = render("out.png", &["--no-antialias"]);
        check_png(&bitonal, false);
        let conflict = run("out.png", &["--antialias", "--no-antialias"]);
        assert!(!conflict.status.success());
        assert!(fs::read(dir.join("out.png")).unwrap() == bitonal);

        #[cfg(feature = "vector")]
        {
            check_png(&render("out.png", &["--mode", "vector"]), true);
            check_png(
                &render("out.png", &["--mode", "vector", "--no-antialias"]),
                false,
            );
        }

        let pdf = render("out.pdf", &[]);
        assert!(pdf.starts_with(b"%PDF"));
        assert!(pdf == render("out.pdf", &["--no-antialias"]));
    }
}

#[cfg(feature = "serve")]
#[test]
fn http_png_quality_is_per_request_and_rejects_invalid_flags() {
    use std::{net::TcpListener, process::Child, time::Duration};
    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let addr = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let _server = Server(
        Command::new(env!("CARGO_BIN_EXE_labelize"))
            .args([
                "serve",
                "--host",
                "127.0.0.1",
                "--port",
                &addr.port().to_string(),
            ])
            .spawn()
            .unwrap(),
    );
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap();
    assert!((0..150).any(|_| {
        if client
            .get(format!("http://{addr}/health"))
            .send()
            .is_ok_and(|r| r.status().is_success())
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
        false
    }));
    let post = |query: &str| {
        client
            .post(format!("http://{addr}/convert?width=24&height=14{query}"))
            .header("content-type", "application/zpl")
            .body(JOB)
            .send()
            .unwrap()
    };
    let render = |query: &str| post(query).error_for_status().unwrap().bytes().unwrap();
    let preview = render("");
    check_png(&preview, true);
    assert!(preview == render("&output=png&antialias=true"));
    check_png(&render("&antialias=false"), false);
    assert!(preview == render("&output=png"));
    assert_eq!(post("&antialias=maybe").status(), 400);
    assert_eq!(post("&antialias=").status(), 400);
    assert_eq!(post("&antialias=true&antialias=false").status(), 400);
    assert!(render("&output=pdf") == render("&output=pdf&antialias=false"));
}
