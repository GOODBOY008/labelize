//! End-to-end checks for `labelize serve --printer-port`: raw jobs go in over
//! TCP and come back through the `/printer` API. Requires the `serve` feature.

#![cfg(feature = "serve")]

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use serde_json::Value;

const ZPL: &str = "^XA^PW400^LL240^FO20,20^A0N,40,40^FDOne^FS^XZ";
const EPL: &str = "N\r\nq384\r\nQ256,24\r\nLO16,16,80,24\r\nP1\r\n";

struct Server {
    child: Child,
    client: Client,
    base: String,
    printer: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Each fixture releases its probes before the child can bind. Keep that
// small window exclusive so another test cannot claim the same HTTP port
// and answer this server's health check. Actual print traffic stays parallel.
static STARTUP: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn free_ports() -> (u16, u16) {
    // Hold both probes until both ports are known, so that they differ.
    let probes = [(); 2].map(|_| TcpListener::bind("127.0.0.1:0").unwrap());
    let [http, printer] = probes.map(|probe| probe.local_addr().unwrap().port());
    (http, printer)
}

impl Server {
    fn start(with_printer: bool, extra: &[&str]) -> Self {
        let _startup = STARTUP.lock().unwrap_or_else(|e| e.into_inner());
        let (http, printer) = free_ports();
        let mut command = Command::new(env!("CARGO_BIN_EXE_labelize"));
        command.args(["serve", "--host", "127.0.0.1", "--port", &http.to_string()]);
        if with_printer {
            command.args(["--printer-port", &printer.to_string()]);
        }
        let child = command
            .args(extra)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut server = Server {
            child,
            client: Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap(),
            base: format!("http://127.0.0.1:{http}"),
            printer,
        };
        let deadline = Instant::now() + Duration::from_secs(15);
        while server
            .client
            .get(format!("{}/health", server.base))
            .send()
            .is_err()
        {
            assert!(
                server.child.try_wait().unwrap().is_none(),
                "labelize serve exited before becoming ready"
            );
            assert!(Instant::now() < deadline, "labelize serve did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            server.child.try_wait().unwrap().is_none(),
            "a different server answered the health check"
        );
        server
    }

    fn connect(&self) -> TcpStream {
        TcpStream::connect(("127.0.0.1", self.printer)).unwrap()
    }

    fn print(&self, job: &[u8]) {
        self.connect().write_all(job).unwrap();
    }

    fn get(&self, path: &str) -> reqwest::blocking::Response {
        self.client
            .get(format!("{}{path}", self.base))
            .send()
            .unwrap()
    }

    fn labels(&self) -> Vec<Value> {
        let state: Value = serde_json::from_slice(&self.get("/printer/labels").bytes().unwrap())
            .expect("JSON list");
        state["labels"].as_array().unwrap().clone()
    }

    /// Wait for the label with this id, then return the list, newest first.
    fn wait_for(&self, id: u64) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let labels = self.labels();
            if labels.iter().any(|label| label["id"] == id) {
                return labels;
            }
            assert!(Instant::now() < deadline, "label {id} missing: {labels:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn image(&self, label: &Value) -> image::GrayImage {
        let response = self.get(&format!("/printer/labels/{}/image", label["id"]));
        assert_eq!(response.status(), 200, "{label}");
        assert_eq!(response.headers()["content-type"], "image/png");
        image::load_from_memory(&response.bytes().unwrap())
            .unwrap()
            .to_luma8()
    }
}

fn ink(image: &image::GrayImage) -> usize {
    image.pixels().filter(|pixel| pixel[0] == 0).count()
}

#[test]
fn zpl_job_shows_every_label_and_copy_at_its_declared_size() {
    let server = Server::start(true, &[]);
    let job = format!("{ZPL}^XA^PW320^LL160^FO20,20^A0N,40,40^FDTwo^FS^PQ2^XZ");
    server.print(job.as_bytes());

    let labels = server.wait_for(3);
    let positions: Vec<_> = labels
        .iter()
        .map(|label| label["label"].as_u64().unwrap())
        .collect();
    assert_eq!(positions, [3, 2, 1], "newest first");
    for label in &labels {
        assert_eq!(label["labels"], 3);
        assert_eq!(label["job"], 1);
        assert_eq!(label["language"], "zpl");
        assert_eq!(label["sender"], "127.0.0.1");
        assert_eq!(label["error"], Value::Null);
    }
    let images: Vec<_> = labels.iter().map(|label| server.image(label)).collect();
    assert_eq!(images[2].dimensions(), (400, 240));
    assert_eq!(images[1].dimensions(), (320, 160));
    assert_eq!(images[0], images[1], "^PQ copies are identical");
    for image in &images {
        assert!(ink(image) > 0);
        assert!(image.pixels().all(|p| p[0] == 0 || p[0] == 255));
    }

    let source = server.get(&format!("/printer/labels/{}/source", labels[0]["id"]));
    assert_eq!(source.headers()["x-content-type-options"], "nosniff");
    assert_eq!(source.bytes().unwrap(), job.as_bytes());
}

#[test]
fn epl_printer_uses_declared_dimensions_without_the_gap() {
    let server = Server::start(true, &[]);
    server.print(EPL.as_bytes());
    let label = &server.wait_for(1)[0];
    assert_eq!(label["language"], "epl");
    assert_eq!(label["error"], Value::Null);
    assert!(label.get("warnings").is_none());
    let image = server.image(label);
    assert_eq!(image.dimensions(), (384, 256), "{label}");
    assert_eq!(ink(&image), 80 * 24);
    assert_eq!(label["width_mm"], 48.0);
    assert_eq!(label["height_mm"], 32.0);
    assert_eq!(
        server.get("/printer/labels/1/source").bytes().unwrap(),
        EPL.as_bytes()
    );
}

#[test]
fn epl_media_is_per_axis_and_persists_only_within_a_job() {
    let server = Server::start(
        true,
        &[
            "--printer-dpmm",
            "12",
            "--printer-width",
            "60",
            "--printer-height",
            "40",
        ],
    );
    let mut connection = server.connect();
    // A declaration before N survives clearing the image. The uneven dot
    // counts must round-trip through millimetres at 12 dots/mm.
    connection
        .write_all(
            b"q385\nN\nLO4,4,16,4\nP1\nN\nQ257,24\nLO4,4,16,4\nP1\nN\nq640\nLO4,4,16,4\nP1\n",
        )
        .unwrap();
    let labels = server.wait_for(3);
    assert_eq!(server.image(&labels[2]).dimensions(), (385, 480));
    assert_eq!(server.image(&labels[1]).dimensions(), (385, 257));
    assert_eq!(server.image(&labels[0]).dimensions(), (640, 257));
    assert_eq!(labels[0]["width_mm"], 640.0 / 12.0);
    assert_eq!(labels[0]["height_mm"], 257.0 / 12.0);

    // Even on this same connection the idle boundary starts a fresh job.
    connection
        .write_all(b"N\nQ192,24\nLO4,4,16,4\nP1\n")
        .unwrap();
    drop(connection);
    let next = &server.wait_for(4)[0];
    assert_eq!(next["job"], 2);
    assert_eq!(server.image(next).dimensions(), (720, 192));
}

#[test]
fn epl_media_warnings_follow_the_affected_pages() {
    let server = Server::start(true, &["--printer-width", "60", "--printer-height", "40"]);
    server.print(
        b"N\nq384\nLO4,4,8,8\nQ256,24\nP1\n\
          N\nQ400,0\nR0,0\nLO4,4,8,8\nP1\n\
          N\nq320\nQ609,B25+5\nLO4,4,8,8\nP1\n\
          N\nQ256,24,+4\nLO4,4,8,8\nP1\n\
          N\nQ256,24\nLO4,4,8,8\nP1\n",
    );
    let labels = server.wait_for(5);
    assert!(labels[4]["warnings"][0]
        .as_str()
        .unwrap()
        .contains("image buffer"));
    assert_eq!(server.image(&labels[3]).dimensions(), (480, 320));
    let warnings = labels[3]["warnings"].to_string();
    assert!(warnings.contains("R overrides q") && warnings.contains("continuous"));
    assert_eq!(server.image(&labels[2]).dimensions(), (320, 609));
    assert!(labels[2]["warnings"][0]
        .as_str()
        .unwrap()
        .contains("black mark"));
    assert_eq!(server.image(&labels[1]).dimensions(), (320, 256));
    assert!(labels[1]["warnings"][0]
        .as_str()
        .unwrap()
        .contains("offset"));
    assert!(labels[0].get("warnings").is_none());
    assert_eq!(server.image(&labels[0]).dimensions(), (320, 256));
}

#[test]
fn epl_bad_media_rejects_the_whole_job_and_oversized_canvases_are_blocked() {
    let server = Server::start(true, &[]);
    let bad = format!("{EPL}N\nQabc,24\nLO4,4,8,8\nP1\n");
    server.print(bad.as_bytes());
    let failed = &server.wait_for(1)[0];
    assert_eq!(failed["labels"], 0, "{failed}");
    assert!(failed["error"]
        .as_str()
        .unwrap()
        .contains("Q command on label 2"));
    assert_eq!(server.get("/printer/labels/1/image").status(), 404);
    assert_eq!(
        server.get("/printer/labels/1/source").bytes().unwrap(),
        bad.as_bytes()
    );

    server.print(b"N\nq32001\nQ256,24\nLO4,4,8,8\nP1\n");
    let oversized = &server.wait_for(2)[0];
    assert!(oversized["error"]
        .as_str()
        .unwrap()
        .contains("pixel limits"));
    assert_eq!(server.get("/printer/labels/2/image").status(), 404);

    for (index, command) in [
        "q0",
        "q-1",
        "q384x",
        "q4294967296",
        "Q0,24",
        "Q256,",
        "Q256,24,",
        "Q256,B24",
        "Q256,24+1+2",
    ]
    .iter()
    .enumerate()
    {
        server.print(format!("N\n{command}\nLO4,4,8,8\nP1\n").as_bytes());
        let label = &server.wait_for(3 + index as u64)[0];
        assert_eq!(label["labels"], 0, "{command}: {label}");
        assert!(label["error"].is_string(), "{command}: {label}");
    }
}

#[test]
fn epl_graphic_bytes_cannot_set_media() {
    let server = Server::start(true, &[]);
    // All 12 bytes, including the apparent q, Q and P lines, belong to GW.
    server.print(b"N\nq384\nQ256,24\nGW0,0,1,12,\nq1\nQ9,8\nP1\n\nP1\n");
    let label = &server.wait_for(1)[0];
    assert_eq!(label["labels"], 1);
    assert_eq!(server.image(label).dimensions(), (384, 256));
    server.print(b"N\nq384\nQ256,24\nGW0,0,1,40,\nq1\nQ9,8\nP1\n");
    let failed = &server.wait_for(2)[0];
    assert!(failed["error"].as_str().unwrap().contains("truncated"));
}

#[test]
fn epl_convert_keeps_the_requested_or_default_canvas() {
    let server = Server::start(true, &[]);
    for mode in [
        "raster",
        #[cfg(feature = "vector")]
        "vector",
    ] {
        for (dimensions, size) in [
            ("", (816, 1216)),
            ("&width=60", (480, 1216)),
            ("&height=40", (816, 320)),
            ("&width=60&height=40", (480, 320)),
        ] {
            let query = format!("?mode={mode}{dimensions}");
            let response = server
                .client
                .post(format!("{}/convert{query}", server.base))
                .body(EPL)
                .send()
                .unwrap();
            assert_eq!(response.status(), 200, "{query}");
            let png = image::load_from_memory(&response.bytes().unwrap()).unwrap();
            assert_eq!((png.width(), png.height()), size, "{query}");
            assert_eq!(png.into_luma8().get_pixel(16, 16)[0], 0, "{query}");
        }
    }
}

#[test]
fn tspl_labels_inherit_the_media_setup_and_graphics_survive_between_zpl_labels() {
    let server = Server::start(true, &["--printer-dpmm", "12"]);
    server.print(
        b"SIZE 50 mm,30 mm\r\nGAP 3 mm,0 mm\r\nCLS\r\nBAR 10,10,100,20\r\nPRINT 1,1\r\n\
          CLS\r\nBAR 10,10,200,20\r\nPRINT 1,1\r\n",
    );
    let labels = server.wait_for(2);
    let [second, first] = [0, 1].map(|i| server.image(&labels[i]));
    assert_eq!(first.dimensions(), (600, 360));
    assert_eq!(second.dimensions(), (600, 360));
    assert_eq!((ink(&first), ink(&second)), (100 * 20, 200 * 20));

    server.print(
        b"~DGR:BOX.GRF,2,1,FFFF^XA^PW120^LL120^FO8,8^XGR:BOX.GRF,1,1^FS^XZ\
          ^XA^PW120^LL120^FO8,8^XGR:BOX.GRF,2,2^FS^XZ",
    );
    let labels = server.wait_for(4);
    assert_eq!(ink(&server.image(&labels[1])), 16);
    assert_eq!(ink(&server.image(&labels[0])), 64);
}

#[test]
fn printer_media_applies_only_when_the_job_declares_no_size() {
    let server = Server::start(true, &["--printer-width", "60", "--printer-height", "40"]);
    server.print(b"^XA^FO20,20^A0N,40,40^FDNo size^FS^XZ");
    server.wait_for(1);
    server.print(ZPL.as_bytes());
    let labels = server.wait_for(2);
    assert_eq!(server.image(&labels[1]).dimensions(), (480, 320));
    assert_eq!(server.image(&labels[0]).dimensions(), (400, 240));
}

#[test]
fn silence_ends_a_job_on_an_open_connection() {
    let server = Server::start(true, &[]);
    let mut connection = server.connect();
    // Split inside a command: the pieces still belong to one job.
    let (head, tail) = ZPL.split_at(20);
    connection.write_all(head.as_bytes()).unwrap();
    connection.flush().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    connection.write_all(tail.as_bytes()).unwrap();
    server.wait_for(1);
    connection.write_all(ZPL.as_bytes()).unwrap();
    let labels = server.wait_for(2);
    assert_eq!(labels.len(), 2);
    assert_eq!(server.image(&labels[0]), server.image(&labels[1]));
}

#[test]
fn failed_jobs_are_listed_and_the_printer_keeps_working() {
    let server = Server::start(true, &[]);
    let invalid = b"N\nq812\nB10,10,0,J,2,4,80,B,\"x\"\nP1\n";
    server.print(invalid);
    let failed = &server.wait_for(1)[0];
    assert_eq!(failed["labels"], 0);
    assert!(failed["error"]
        .as_str()
        .unwrap()
        .contains("unsupported bar code type"));
    assert_eq!(server.get("/printer/labels/1/image").status(), 404);
    assert_eq!(
        server.get("/printer/labels/1/source").bytes().unwrap(),
        &invalid[..]
    );

    server.print(b"^XA^FO20,20^A0N,40,40^FDMany^FS^PQ99999^XZ");
    let error = server.wait_for(2)[0]["error"].to_string();
    assert!(error.contains("500 label limit"), "{error}");

    // The server may close the connection before the last bytes are sent.
    let _ = server.connect().write_all(&vec![b' '; 9 * 1024 * 1024]);
    let error = server.wait_for(3)[0]["error"].to_string();
    assert!(error.contains("exceeds 8 MiB"), "{error}");

    // Opening the port without sending a job is not a label.
    drop(server.connect());
    server.print(b"\r\n");
    server.print(ZPL.as_bytes());
    let labels = server.wait_for(4);
    assert_eq!(labels.len(), 4);
    assert_eq!(labels[0]["error"], Value::Null);
}

#[test]
fn history_keeps_the_newest_labels_until_cleared() {
    let server = Server::start(true, &["--printer-history", "2"]);
    server.print(ZPL.replace("^XZ", "^PQ5^XZ").as_bytes());
    let labels = server.wait_for(2);
    let positions: Vec<_> = labels.iter().map(|label| label["label"].clone()).collect();
    assert_eq!(positions, [5, 4]);
    server.print(ZPL.as_bytes());
    let ids: Vec<_> = server
        .wait_for(3)
        .iter()
        .map(|label| label["id"].clone())
        .collect();
    assert_eq!(ids, [3, 2]);
    assert_eq!(server.get("/printer/labels/1/image").status(), 404);

    let cleared = server
        .client
        .delete(format!("{}/printer/labels", server.base))
        .send()
        .unwrap();
    assert_eq!(cleared.status(), 204);
    assert!(server.labels().is_empty());
    let page = server.get("/printer");
    assert_eq!(page.status(), 200);
    assert_eq!(page.headers()["content-type"], "text/html; charset=utf-8");
}

#[test]
fn printer_is_off_by_default() {
    let server = Server::start(false, &[]);
    for path in ["/printer", "/printer/labels"] {
        assert_eq!(server.get(path).status(), 404, "{path}");
    }
    assert!(TcpStream::connect(("127.0.0.1", server.printer)).is_err());
}

#[test]
fn invalid_printer_options_fail_at_startup() {
    let _startup = STARTUP.lock().unwrap_or_else(|e| e.into_inner());
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = taken.local_addr().unwrap().port().to_string();
    let http = free_ports().0.to_string();
    for (options, expected) in [
        (&["--printer-dpmm", "8"][..], "--printer-port"),
        (
            &["--printer-port", "9100", "--printer-dpmm", "10"],
            "6, 8, 12, or 24",
        ),
        (
            &["--printer-port", "9100", "--printer-width", "0"],
            "positive number",
        ),
        (
            &["--printer-port", "9100", "--printer-history", "0"],
            "1..=500",
        ),
        (
            &["--printer-port", &taken],
            "failed to open the printer port",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_labelize"))
            .args(["serve", "--host", "127.0.0.1", "--port", &http])
            .args(options)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{options:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(expected), "{options:?}: {stderr}");
    }
}

#[test]
fn unfinished_second_label_fails_the_whole_job_in_each_language() {
    let server = Server::start(true, &[]);
    let cases: &[(&str, &[u8], &[u8])] = &[
        (
            "zpl",
            include_bytes!("../testdata/page-order/two_pages.zpl"),
            b"^XZ",
        ),
        (
            "epl",
            include_bytes!("../testdata/page-order/two_pages.epl"),
            b"P1",
        ),
        (
            "tspl",
            include_bytes!("../testdata/page-order/two_pages.tspl"),
            b"PRINT 1,1",
        ),
        (
            "cpcl",
            include_bytes!("../testdata/page-order/two_pages.cpcl"),
            b"PRINT",
        ),
        (
            "dpl",
            include_bytes!("../testdata/page-order/two_pages.dpl"),
            b"E",
        ),
    ];
    let mut id = 0;
    for &(language, whole, end) in cases {
        let partial = whole.trim_ascii_end().strip_suffix(end).unwrap();
        server.print(partial);
        id += 1;
        let failed = &server.wait_for(id)[0];
        assert_eq!(failed["language"], language);
        assert_eq!(failed["labels"], 0, "{failed}");
        assert_eq!(failed["error_page"], 2);
        assert_eq!(
            failed["error_bytes"],
            serde_json::json!({"start":partial.len(),"end":partial.len()})
        );
        assert_eq!(failed["integrity"]["code"], "job.incomplete");
        assert_eq!(failed["integrity"]["source_format"], 2);
        assert_eq!(failed["integrity"]["input_complete"], false);
        assert!(failed["integrity"]["expected_terminator"].is_string());
        assert!(
            failed["error"].as_str().unwrap().contains("missing"),
            "{failed}"
        );
        assert_eq!(
            server.get(&format!("/printer/labels/{id}/image")).status(),
            404
        );
        assert_eq!(
            server
                .get(&format!("/printer/labels/{id}/source"))
                .bytes()
                .unwrap(),
            partial
        );

        // File previews intentionally still allow an unfinished tail.
        let response = server
            .client
            .post(format!("{}/convert", server.base))
            .body(partial.to_vec())
            .send()
            .unwrap();
        assert_eq!(response.status(), 200, "{language}");
        server.print(whole);
        id += 2;
        let labels = server.wait_for(id);
        assert_eq!(labels[0]["job"], labels[1]["job"]);
        assert_eq!(labels[0]["labels"], 2, "{language}");
        assert_eq!(labels[0]["error"], Value::Null);
    }
}

#[test]
fn idle_boundary_rejects_a_partial_format_and_accepts_the_next_job() {
    let server = Server::start(true, &[]);
    let mut connection = server.connect();
    write!(connection, "{ZPL}^XA^FDunfinished^FS").unwrap();
    let first = &server.wait_for(1)[0];
    assert_eq!(first["labels"], 0, "{first}");
    assert!(first["error"].as_str().unwrap().contains("missing ^XZ"));
    connection.write_all(ZPL.as_bytes()).unwrap();
    drop(connection);
    let labels = server.wait_for(2);
    assert_eq!(labels[0]["error"], Value::Null);
    assert_eq!(labels[0]["job"], 2);
}

#[test]
fn reset_does_not_commit_even_a_complete_looking_prefix() {
    let server = Server::start(true, &[]);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .unwrap();
    let mut connection = runtime.block_on(async {
        let stream = tokio::net::TcpStream::connect(("127.0.0.1", server.printer))
            .await
            .unwrap();
        stream.set_zero_linger().unwrap();
        stream.into_std().unwrap()
    });
    connection.write_all(ZPL.as_bytes()).unwrap();
    // Let the loopback write reach the receiver before aborting the connection.
    std::thread::sleep(Duration::from_millis(100));
    drop(connection);
    let failed = &server.wait_for(1)[0];
    assert_eq!(failed["labels"], 0, "{failed}");
    assert!(failed["error"].as_str().unwrap().contains("interrupted"));
    assert_eq!(
        server.get("/printer/labels/1/source").bytes().unwrap(),
        ZPL.as_bytes()
    );
    assert_eq!(server.get("/printer/labels/1/image").status(), 404);
}

#[test]
fn binary_commands_cannot_supply_a_missing_print_terminator() {
    let server = Server::start(true, &[]);
    // All eight bytes, including the apparent PRINT line, belong to BITMAP.
    let partial = b"SIZE 40 mm,20 mm\r\nCLS\r\nBITMAP 0,0,1,8,0,\nPRINT\r\n";
    server.print(partial);
    let failed = &server.wait_for(1)[0];
    assert!(failed["error"].as_str().unwrap().contains("missing PRINT"));
    server.print(&[&partial[..], b"\r\nPRINT 1,1\r\n"].concat());
    let labels = server.wait_for(2);
    assert_eq!(labels[0]["error"], Value::Null, "{labels:?}");
    assert!(ink(&server.image(&labels[0])) > 0);
}

#[test]
fn epl_accepts_an_optional_copy_count_but_rejects_a_cut_off_command() {
    let server = Server::start(true, &[]);
    server.print(b"N\nLO4,4,16,4\nP2,1\n");
    assert_eq!(server.wait_for(1)[0]["labels"], 1);
    server.print(b"N\nLO4,4,16,4\nP2,");
    assert_eq!(server.wait_for(2)[0]["labels"], 0);
}

#[test]
fn label_limit_also_applies_to_non_zpl_jobs() {
    let server = Server::start(true, &[]);
    let pages: &[&[u8]] = &[
        b"N\nLO4,4,16,4\nP1\n",
        b"CLS\nBAR 4,4,16,4\nPRINT 1,1\n",
        b"! 0 203 203 40 1\nLINE 4 4 19 4 3\nEND\n",
        b"\x02L\rD11\rm\r1X1100000400005L020005\rX\r",
    ];
    for (index, page) in pages.iter().enumerate() {
        server.print(&page.repeat(501));
        let failed = &server.wait_for(index as u64 + 1)[0];
        assert_eq!(failed["labels"], 0, "{failed}");
        assert!(
            failed["error"]
                .as_str()
                .unwrap()
                .contains("500 label limit"),
            "{failed}"
        );
    }
}

#[test]
fn capture_and_embedded_jobs_share_geometry_order_copies_and_errors() {
    use labelize::job::{prepare, prepare_with_report, AnalysisTarget, JobOptions};
    let server = Server::start(true, &[]);
    let mut id = 0;
    for job in [
        b"^XA^PW384^LL256^FO2,2^FDtest^FS^PQ2^XZ".as_slice(),
        EPL.as_bytes(),
        b"N\nq480\nQ320,24\nLO10,10,80,24\nB520,30,0,1,2,2,50,N,\"A123\"\nP1\n",
        b"SIZE 40 mm,24 mm\nCLS\nBAR 1,1,3,3\nPRINT 1\nCLS\nBAR 4,4,5,5\nPRINT 1\n",
        include_bytes!("../testdata/page-order/two_pages.cpcl"),
        include_bytes!("../testdata/page-order/two_pages.dpl"),
    ] {
        let analyzed =
            prepare_with_report(job, &JobOptions::default(), &AnalysisTarget::default()).unwrap();
        let prepared = analyzed.prepared();
        server.print(job);
        id += prepared.pages().len() as u64;
        let entries = server.wait_for(id);
        for page in prepared.pages() {
            let listing = &entries[prepared.pages().len() - page.number];
            assert_eq!(listing["language"], prepared.language().name());
            assert_eq!(listing["label"], page.number);
            assert_eq!(listing["labels"], prepared.pages().len());
            assert_eq!(
                listing["geometry"],
                serde_json::to_value(page.geometry()).unwrap()
            );
            assert_eq!(listing["copy"], page.copy);
            assert_eq!(listing["copies"], page.copies);
            let report = &analyzed.report().pages[page.number - 1];
            let mut analysis = serde_json::to_value(report).unwrap();
            analysis["version"] = serde_json::json!(2);
            assert_eq!(listing["analysis"], analysis);
            let expected = labelize::render_label_with_output(
                page.label(),
                page.geometry().drawer_options(false),
                Default::default(),
                false,
            )
            .unwrap();
            assert_eq!(
                server.image(listing),
                image::load_from_memory(&expected).unwrap().to_luma8()
            );
        }
    }
    for bytes in [
        b"N\nQabc,20\nLO4,4,4,4\nP1".as_slice(),
        b"^XA^FO1,2^FDunfinished^FS",
        b"^XA^GFB,100,100,1,\x80",
    ] {
        let error = prepare(bytes, &JobOptions::default()).unwrap_err();
        server.print(bytes);
        id += 1;
        let failure = &server.wait_for(id)[0];
        assert_eq!(failure["error_code"], error.code);
        assert_eq!(failure["error_page"], serde_json::json!(error.page));
        assert_eq!(failure["error_bytes"], serde_json::json!(error.bytes));
        assert!(failure.get("analysis").is_none());
    }
}

#[test]
fn complete_job_review_precedes_history_truncation() {
    let server = Server::start(true, &["--printer-history", "1"]);
    let first = b"N\nq384\nQ256,24\nLO10,10,80,24\nP1\n";
    server.print(first);
    let clean = &server.wait_for(1)[0];
    let img = server.image(clean);
    assert_eq!(img.dimensions(), (384, 256));
    assert_eq!(ink(&img), 1920);
    assert_eq!(clean["analysis"]["summary"]["warnings"], 0);
    assert!(clean.get("warnings").is_none());

    let next = format!(
        "N\nq480\nQ320,24\n{}B520,30,0,1,2,2,50,N,\"Confidential\"\nP1\n",
        "LO470,1,25,8\n".repeat(63)
    );
    let both = [first.as_slice(), next.as_bytes()].concat();
    server.print(&both);
    let label = &server.wait_for(2)[0];
    assert_eq!(label["labels"], 2);
    assert_eq!(label["analysis"]["number"], 2);
    assert_eq!(label["analysis"]["summary"]["outside_barcodes"], 1);
    assert_eq!(label["analysis"]["summary"]["omitted"], 0);
    assert_eq!(label["analysis"]["findings"].as_array().unwrap().len(), 64);
    assert!(!label.to_string().contains("Confidential"));
    assert!(label["warnings"].as_array().is_some_and(|v| !v.is_empty()));
    // Critical output evidence must fit. Never downgrade to summarized
    // success when the v2 layout report alone would omit an example.
    let excess = next.replace("Q320,24\n", "Q320,24\nLO470,1,25,8\n");
    server.print(&[first.as_slice(), excess.as_bytes()].concat());
    let rejected = &server.wait_for(3)[0];
    assert_eq!(rejected["error_code"], "limit.exceeded");
    assert_eq!(rejected["labels"], 0);
    assert!(rejected.get("quality").is_none());
    server.print(&[both.as_slice(), b"N\nGW10,20,4,16,abc"].concat());
    let failed = &server.wait_for(4)[0];
    assert_eq!(failed["error_code"], "data.truncated");
    assert_eq!(failed["error_page"], 3);
    assert_eq!(failed["labels"], 0);
    assert!(failed.get("analysis").is_none());
    assert_eq!(server.get("/printer/labels/4/image").status(), 404);
    drop(server);
    assert!(Server::start(true, &[]).labels().is_empty());
}

#[test]
fn a_missing_pdf417_rejects_the_entire_job_before_history_eviction() {
    let server = Server::start(true, &["--printer-history", "1"]);
    let a = "^XA^PW480^LL320^FO10,10^GB32,32,32^FS^XZ";
    let symbol = "^B7N,5,2,3,3,Y^FD344566700123456789012345678901234567890123456789^FS";
    let b = format!("^XA^FO30,30{symbol}^PQ2^XZ");
    let source = format!("{a}{b}{a}");
    let begin = source.find(symbol).unwrap();
    server.print(source.as_bytes());
    let entries = server.wait_for(1);
    let failed = &entries[0];
    assert_eq!(failed["labels"], 0, "{failed}");
    assert_eq!(failed["error_code"], "job.invalid");
    assert_eq!(failed["integrity"]["code"], "job.page_loss");
    assert_eq!(
        failed["integrity"]["missing_pages"],
        serde_json::json!([2, 3])
    );
    assert_eq!(
        failed["integrity"]["affected_copies"],
        serde_json::json!([1, 2])
    );
    assert_eq!(failed["integrity"]["input_complete"], true);
    assert_eq!(failed["integrity"]["expected_pages"], 4);
    assert_eq!(failed["error_page"], 2);
    assert_eq!(
        failed["error_bytes"],
        serde_json::json!({"start":begin, "end":begin+symbol.len()})
    );
    let message = failed["error"].as_str().unwrap();
    assert!(
        message.contains("PDF417") && message.contains("pages 2-3 of 4"),
        "{message}"
    );
    assert!(!failed.to_string().contains("344566700123456789"));
    assert!(failed.get("analysis").is_none());
    assert_eq!(server.get("/printer/labels/1/image").status(), 404);
    assert_eq!(
        server
            .get("/printer/labels/1/source")
            .bytes()
            .unwrap()
            .as_ref(),
        source.as_bytes()
    );

    // No entries, IDs or warning state leak from the rejected batch.
    server.print(source.replace(",3,3,Y", ",,,Y").as_bytes());
    let clean = &server.wait_for(2)[0];
    assert_eq!(clean["labels"], 4);
    assert_eq!(clean["label"], 4);
    assert_eq!(clean["analysis"]["format"], 3);
    assert_eq!(clean["analysis"]["summary"]["warnings"], 0);
    assert_eq!(server.image(clean).dimensions(), (480, 320));
}

#[test]
fn retained_page_warns_about_omissions_after_history_eviction() {
    let server = Server::start(true, &["--printer-history", "1"]);
    let data = b"^XA^FO10,10^B7N,5,2,3,3,Y^FD123456789012345^FS^FO1,1^GB40,40,5^FS^PQ2^XZ^XA^FO1,1^GB40,40,5^FS^XZ";
    server.print(data);
    let entry = &server.wait_for(1)[0];
    assert_eq!(entry["integrity"]["actual_pages"], 3);
    assert_eq!(entry["integrity"]["capacity_barcodes"], 2);
    assert_eq!(entry["integrity"]["page"]["actual_page"], 3);
    assert_eq!(entry["integrity"]["page"]["missing_barcodes"], 0);
    assert!(entry["warnings"][0]
        .as_str()
        .unwrap()
        .contains("Other pages"));
}

#[test]
fn a_pdf417_omission_with_remaining_ink_is_previewed_with_a_warning() {
    let server = Server::start(true, &[]);
    let data = b"^XA^FO10,10^B7N,5,2,3,3,Y^FD123456789012345^FS^FO10,100^A0N,42,42^FDText^FS^XZ";
    server.print(data);
    let entry = &server.wait_for(1)[0];
    assert_eq!(entry["labels"], 1);
    assert!(entry["error"].is_null());
    assert_eq!(entry["analysis"]["version"], 2);
    assert_eq!(entry["analysis"]["summary"]["outside_barcodes"], 0);
    assert_eq!(entry["analysis"]["summary"]["omitted"], 0);
    assert_eq!(entry["integrity"]["version"], 3);
    assert_eq!(entry["integrity"]["capacity_barcodes"], 1);
    assert_eq!(
        entry["integrity"]["page"]["omissions"][0]["reason"],
        "barcode.capacity"
    );
    assert!(entry["warnings"][0].as_str().unwrap().contains("PDF417"));
    assert!(!entry.to_string().contains("123456789012345"));
    assert!(ink(&server.image(entry)) > 0);

    // HTTP conversion keeps its existing printer rendering behavior.
    let png = server
        .client
        .post(format!("{}/convert?width=60&height=40&dpmm=8", server.base))
        .header("content-type", "application/zpl")
        .body(data.to_vec())
        .send()
        .unwrap();
    assert_eq!(png.status(), 200);
    let image = image::load_from_memory(&png.bytes().unwrap())
        .unwrap()
        .to_luma8();
    assert_eq!(image.dimensions(), (480, 320));
    assert!(ink(&image) > 0);
    assert_eq!(server.labels().len(), 1);
}

#[test]
fn omitted_cpcl_symbol_fails_the_capture_without_publishing_a_prefix() {
    let server = Server::start(true, &[]);
    let page = "! 0 200 200 320 1\r\nTEXT 0 0 20 20 A\r\nPRINT\r\n";
    let field = "BARCODE 128 2 5 60 30 80 ABC123";
    for (i, other) in ["", "TEXT 0 0 20 20 B\r\n"].iter().enumerate() {
        let data = format!("{page}! 0 200 200 320 1\r\n{other}{field}\r\nPRINT\r\n{page}");
        server.print(data.as_bytes());
        let entries = server.wait_for((i + 1) as u64);
        assert_eq!(entries.len(), i + 1);
        let bad = &entries[0];
        let start = data.find(field).unwrap();
        assert_eq!(bad["labels"], 0);
        assert_eq!(bad["error_code"], "job.invalid");
        assert_eq!(bad["error_page"], 2);
        assert_eq!(
            bad["error_bytes"],
            serde_json::json!(start..start + field.len())
        );
        assert_eq!(
            server
                .get(&format!("/printer/labels/{}/image", bad["id"]))
                .status(),
            404
        );
    }
    server.print(page.as_bytes());
    assert_eq!(server.wait_for(3)[0]["labels"], 1);
}

#[test]
fn an_opt_in_capture_expands_sets_once_and_rejects_over_limit_batches() {
    let server = Server::start(true, &["--printer-declared-copies"]);
    server.print(b"N\nq384\nQ256,24\nLO16,16,80,24\nP2,3\n");
    let entries = server.wait_for(6);
    assert_eq!(entries.len(), 6);
    for (i, label) in entries.iter().rev().enumerate() {
        assert_eq!(label["copy"], i + 1);
        assert_eq!(label["copies"], 6);
        assert_eq!(
            label["batch"],
            serde_json::json!({"sets":2,"copies_per_set":3})
        );
        assert_eq!(label["integrity"]["expected_pages"], 6);
    }
    server.print(b"N\nLO1,1,30,15\nP1\nN\nLO1,1,30,15\nP500\n");
    let failed = server.wait_for(7);
    assert_eq!(failed.len(), 7);
    assert_eq!(failed[0]["error_code"], "limit.exceeded");
    assert_eq!(failed[0]["error_page"], 2);
    assert_eq!(failed[0]["labels"], 0);
    server.print(b"^XA^FO12,8^GB48,28,4^FS^PQ2^XZ");
    assert_eq!(server.wait_for(9)[0]["labels"], 2);
}

#[test]
fn file_origin_does_not_leak_between_requests() {
    let server = Server::start(false, &[]);
    let matrix: Value =
        serde_json::from_slice(include_bytes!("../testdata/quality/conversions.json")).unwrap();
    for body in matrix["jobs"].as_array().unwrap() {
        let job = body.as_str().unwrap();
        for row in matrix["pixels"].as_array().unwrap() {
            let query = row["query"].as_str().unwrap();
            if !cfg!(feature = "vector") && query.starts_with("mode=vector") {
                continue;
            }
            for param in ["&epl_origin=centered", ""] {
                let url = format!("{}/convert?{query}{param}", server.base);
                let mut request = server.client.post(url).body(job.to_owned());
                if !param.is_empty() {
                    request = request.header("Content-Type", "application/epl");
                }
                let response = request.send().unwrap().error_for_status().unwrap();
                let img = image::load_from_memory(&response.bytes().unwrap())
                    .unwrap()
                    .into_luma8();
                assert_eq!(serde_json::json!(img.dimensions()), row["size"]);
                let offset = if param.is_empty() || !job.contains("q384") {
                    0
                } else {
                    (img.width() - 384) / 2
                };
                let x = (0..img.width()).find(|x| img.get_pixel(*x, 10)[0] == 0);
                assert_eq!(x, Some(10 + offset), "{query} {param}");
            }
        }
    }
    for params in [
        "epl_origin=bad",
        "epl_origin=",
        "epl_origin=legacy&epl_origin=centered",
    ] {
        let r = server
            .client
            .post(format!("{}/convert?{params}", server.base))
            .body(EPL)
            .send()
            .unwrap();
        assert_eq!(r.status(), 400);
    }
}

#[test]
fn job_and_capture_agree_on_final_ink_source_commands_and_approximation() {
    use labelize::job::{prepare_with_quality, AnalysisTarget, CopyPolicy, JobOptions};
    let server = Server::start(true, &["--printer-declared-copies"]);
    let mut id = 0;
    for bytes in [
        include_bytes!("../testdata/quality/bytes/cpcl-legacy-mark.job").as_slice(),
        include_bytes!("../testdata/quality/bytes/cpcl-legacy-blank.job").as_slice(),
        include_bytes!("../testdata/quality/bytes/aztec-normal.job").as_slice(),
        include_bytes!("../testdata/quality/bytes/aztec-reverse.job").as_slice(),
        include_bytes!("../testdata/quality/bytes/aztec-larger.job").as_slice(),
        b"N\nq384\nQ256,24\nb32,32,D,v,\"CHECK\"\nP2,2\n",
        b"N\nq384\nQ256,24\nB60,60,0,1,2,4,40,N,\"ABC123\"\nLO262,60,10,5\nP1\n",
    ] {
        let checked = prepare_with_quality(
            bytes,
            &JobOptions::default(),
            &AnalysisTarget::default(),
            CopyPolicy::Declared,
        )
        .unwrap();
        server.print(bytes);
        let q = checked.quality();
        id += q.pages.len() as u64;
        let list = server.wait_for(id);
        for (item, p) in list.iter().take(q.pages.len()).zip(q.pages.iter().rev()) {
            assert_eq!(item["quality"]["version"], 1);
            assert_eq!(item["quality"]["page"], serde_json::to_value(p).unwrap());
            assert_eq!(item["quality"]["warnings"], q.warnings);
            assert_eq!(item["quality"]["damaged_barcodes"], q.damaged_barcodes);
            assert_eq!(item["quality"]["missing_barcodes"], q.missing_barcodes);
            assert_eq!(item["analysis"]["version"], 2);
            assert_eq!(item["integrity"]["version"], 3);
            assert!(!item.to_string().contains("ABC123"));
            let page = &checked.verified().prepared().pages()[p.page - 1];
            let actual = server.image(item);
            let expected = labelize::render_label_with_output(
                page.label(),
                page.geometry().drawer_options(false),
                Default::default(),
                false,
            )
            .unwrap();
            assert_eq!(
                actual,
                image::load_from_memory(&expected).unwrap().to_luma8()
            );
            assert_eq!(item.get("warnings").is_some(), !p.findings.is_empty());
        }
    }
}

#[test]
fn network_preview_keeps_damage_warnings_next_to_unrelated_clipping() {
    let server = Server::start(true, &[]);
    server.print(
        b"N\nq384\nQ256,24\nB60,60,0,1,2,4,40,N,\"ABC123\"\nLO80,60,20,20\nLO380,140,20,15\nP1\n",
    );
    let item = &server.wait_for(1)[0];
    assert_eq!(item["analysis"]["summary"]["partial"], 1);
    assert_eq!(item["quality"]["page"]["damaged_barcodes"], 1);
    let messages = item["warnings"].as_array().unwrap();
    assert!(messages.contains(&item["analysis"]["findings"][0]["message"]));
    assert!(messages
        .iter()
        .any(|m| m.as_str().unwrap().contains("may not scan")));
}

#[test]
fn truncated_history_keeps_batch_risk_and_rejected_jobs_never_have_quality_success() {
    let server = Server::start(true, &["--printer-history", "1"]);
    let job=b"N\nq384\nQ256,24\nB60,60,0,1,2,4,40,N,\"ABC123\"\nLO80,60,20,20\nP1\nN\nLO5,5,20,20\nP1\n";
    server.print(job);
    let entries = server.wait_for(1);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["quality"]["damaged_barcodes"], 1);
    assert_eq!(entries[0]["quality"]["page"]["page"], 2);
    assert_eq!(entries[0]["quality"]["page"]["damaged_barcodes"], 0);
    assert!(entries[0]["warnings"].as_array().unwrap()[0]
        .as_str()
        .unwrap()
        .contains("Another page"));
    server.print(&[job.as_slice(), b"N\nb40,40,Q,iM,\"X\"\nP1\n"].concat());
    let entry = &server.wait_for(2)[0];
    assert_eq!(entry["labels"], 0);
    assert_eq!(entry["error_page"], 3);
    assert!(entry.get("quality").is_none());
    assert_eq!(server.get("/printer/labels/2/image").status(), 404);
}
