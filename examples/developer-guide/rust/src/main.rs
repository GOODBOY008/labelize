use labelize::{render_pdf, render_png, Language, PrintTemplate, RenderOptions, TemplateValues};
use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let language = env::args().nth(1).unwrap_or_else(|| "zpl".into());
    let lang = Language::from_name(&language).ok_or("Unknown printer language")?;
    let directory = if language == "zpl" { "." } else { "templates" };
    let source = format!("{directory}/shipping.tpl.{language}");
    let bytes = fs::read(source)?;
    let template = PrintTemplate::load(lang, &bytes)?;

    let options = RenderOptions {
        language: Some(lang),
        dpmm: 8,
        width_mm: Some(100.0),
        height_mm: Some(50.0),
        ..Default::default()
    };
    let out = PathBuf::from("out/rust").join(&language);
    fs::create_dir_all(&out)?;

    for name in ["order", "next"] {
        let data = fs::read(format!("{name}.json"))?;
        let values: TemplateValues = serde_json::from_slice(&data)?;
        let job = template.fill(&values)?;
        let png = render_png(&job, options.clone())?;
        let pdf = render_pdf(&job, options.clone())?;

        fs::write(out.join(format!("{name}.{language}")), &job)?;
        fs::write(out.join(format!("{name}.png")), png.bytes)?;
        fs::write(out.join(format!("{name}.pdf")), pdf.bytes)?;
        println!("{name}  {} bytes  PNG + PDF", job.len());
    }
    Ok(())
}
