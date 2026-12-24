//! Standalone client with no CLI, HTTP, serde or runtime dependency.
use labelize::job::{prepare, JobOptions, Source};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let job = prepare(
        b"N\nq384\nQ256,24\nLO16,16,80,24\nP1\n",
        &JobOptions::default(),
    )?;
    let page = &job.pages()[0];
    let geometry = page.geometry();
    assert_eq!(geometry.size(), (384, 256));
    assert_eq!(geometry.width_source, Source::Declared);
    assert!(job.diagnostics().next().is_none());
    let png = labelize::render_label_with_output(
        page.label(),
        geometry.drawer_options(false),
        labelize::OutputOptions::default(),
        false,
    )?;
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    #[cfg(feature = "vector")]
    {
        let scene = labelize::LabelScene::new(page.label(), geometry.drawer_options(false))?;
        assert!(scene.to_pdf()?.starts_with(b"%PDF"));
    }
    println!("{} x {} dots", geometry.width_dots, geometry.height_dots);
    Ok(())
}
