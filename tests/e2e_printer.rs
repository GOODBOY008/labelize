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

fn free_ports() -> (u16, u16) {
    // Hold both probes until both ports are known, so that they differ.
    let probes = [(); 2].map(|_| TcpListener::bind("127.0.0.1:0").unwrap());
    let [http, printer] = probes.map(|probe| probe.local_addr().unwrap().port());
    (http, printer)
}

impl Server {
    fn start(with_printer: bool, extra: &[&str]) -> Self {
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
        let server = Server {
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
            assert!(Instant::now() < deadline, "labelize serve did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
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
    let invalid = b"N\nq812\nB10,10,0,9,2,4,80,B,\"x\"\nP1\n";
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
