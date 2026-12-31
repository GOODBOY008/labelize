//! The normal template binder handles data escaping, code sets and length
//! prefixes. These field delimiters never contain the input sample.
use super::*;
use crate::barcodes;
use crate::elements::barcode_datamatrix::DatamatrixRatio;
use crate::template::barcode::normalize_linear;

/// A one-module bitmap without the quiet zone. Linear symbols have one
/// row, for stretching within a design. Use [Target::place] for the full
/// native bar and guard geometry.
pub struct Symbol {
    pub modules: image::RgbaImage,
    pub caption: String,
    /// PDF417 automatic columns resolved by the encoder for this value.
    pub resolved: Barcode,
    original: Barcode,
    // The image and resolved descriptor are public legacy fields. Do not
    // size one symbology and emit another if a caller replaces either.
    pub(super) encoded_geometry: (Barcode, (u32, u32)),
}

impl Symbol {
    /// Keep automatic columns when the device can resolve them during
    /// binding. Other languages need the encoder's explicit column count.
    pub fn for_target(&self, target: Target) -> Barcode {
        if target.pdf417_options().automatic_at_bind {
            self.original
        } else {
            self.resolved
        }
    }
}

/// A native field surrounding a slot. Pass the codec and parameters to a
/// Labelize template, never interpolate unescaped user data into a command.
/// For ZPL, put the expression between the returned ^FD prefix and ^FS.
#[derive(Debug)]
#[non_exhaustive]
pub struct Command {
    pub(super) target: Target,
    pub(super) base_kind: &'static str,
    pub head: String,
    pub codec: String,
    pub tail: &'static str,
    pub parameters: String,
}

impl Command {
    /// Field marker used for the main symbol or text. Caption markers
    /// use the symbol name followed by "-caption".
    pub fn kind(&self) -> &'static str {
        self.base_kind
    }
}

impl Barcode {
    pub fn encode(self, value: &str) -> Result<Symbol> {
        self.encode_checked(value).map_err(Into::into)
    }

    /// Encode once. An invalid payload is never permission to flatten it.
    pub fn encode_checked(self, value: &str) -> DeviceResult<Symbol> {
        let invalid = |detail| DeviceIssue::invalid("barcode.encoding", detail).symbol(self);
        if value.is_empty() {
            return Err(
                DeviceIssue::invalid("barcode.empty", "Barcode data is empty").symbol(self),
            );
        }
        let mut resolved = self;
        let caption = if self.matrix() {
            value.to_owned()
        } else {
            normalize_linear(self.name(), value, true).map_err(invalid)?
        };
        let img = match self {
            Code128 => barcodes::code128::encode_auto(value, 1, 1),
            Code39 => barcodes::code39::encode(value, 1, 3., 1),
            Ean13 => barcodes::ean13::encode(&caption, 1, 1).map(|s| s.image),
            Ean8 => barcodes::ean8::encode(&caption, 1, 1).map(|s| s.image),
            Upca => barcodes::upca::encode(&caption, 1, 1).map(|s| s.image),
            Itf => barcodes::twooffive::encode(value, 1, 3., 1, false),
            Qr(level) => barcodes::qrcode::encode(value, 1, level),
            DataMatrix { rectangular } => barcodes::datamatrix::encode_with_ratio(
                value,
                1,
                0,
                0,
                Some(if rectangular {
                    DatamatrixRatio::Rectangular
                } else {
                    DatamatrixRatio::Square
                }),
            ),
            Pdf417 { columns, security } => {
                let plan = barcodes::pdf417_encoding::text_layout(value, columns, security)
                    .map_err(invalid)?;
                resolved = Pdf417 {
                    columns: plan.columns,
                    security,
                };
                barcodes::pdf417::encode(
                    value,
                    3,
                    security.into(),
                    plan.columns.into(),
                    0,
                    false,
                    1,
                )
            }
            Aztec => barcodes::aztec::encode(value, 1, 0),
        }
        .map_err(invalid)?;
        let modules = match self {
            Qr(_) => {
                let [l, t, r, b] = self.margin_policy().encoder_modules.map(u32::from);
                image::imageops::crop_imm(&img, l, t, img.width() - l - r, img.height() - t - b)
                    .to_image()
            }
            _ if !self.matrix() => image::imageops::crop_imm(&img, 0, 0, img.width(), 1).to_image(),
            _ => img,
        };
        Ok(Symbol {
            original: self,
            encoded_geometry: (resolved, modules.dimensions()),
            modules,
            caption,
            resolved,
        })
    }

    /// Slot metadata for LABELIZE-TPL/1.
    pub fn parameters(self) -> String {
        match self {
            Qr(level) => format!("{level:?}"),
            DataMatrix { rectangular } => if rectangular { "rectangle" } else { "square" }.into(),
            Pdf417 { columns, security } => format!("{columns},{security}"),
            _ => "-".into(),
        }
    }
}

impl Target {
    /// Generate the command around a variable field. Use the resolved
    /// symbol for languages that require a fixed PDF417 column count.
    pub fn barcode(
        self,
        kind: Barcode,
        ink: InkBox,
        module: u32,
        reverse: bool,
    ) -> Result<Command> {
        self.barcode_checked(kind, ink, module, reverse)
            .map_err(Into::into)
    }

    /// Construct the same command as [Self::barcode], preserving device reasons.
    pub fn barcode_checked(
        self,
        kind: Barcode,
        ink: InkBox,
        module: u32,
        reverse: bool,
    ) -> DeviceResult<Command> {
        let p = self.validate_barcode(kind, ink, module, reverse)?;
        self.command_for(kind, ink, p, reverse)
    }

    pub(super) fn validate_barcode(
        self,
        kind: Barcode,
        ink: InkBox,
        module: u32,
        reverse: bool,
    ) -> DeviceResult<Placement> {
        let issue = |code, detail: &str| DeviceIssue::invalid(code, detail).at(self).symbol(kind);
        if reverse && !self.supports_reverse() {
            return Err(issue(
                "field.reverse",
                "Reverse-color fields are unavailable for this target",
            )
            .fixed());
        }
        if let Pdf417 { columns, security } = kind {
            let rules = self.pdf417_options();
            if columns > rules.max_columns
                || security > rules.max_security
                || (columns == 0 && !rules.automatic_at_bind)
            {
                let message =
                    "Resolve the PDF417 columns and correction level before field generation";
                if security > rules.max_security {
                    return Err(issue("barcode.pdf417_security", message).value(
                        Unit::Level,
                        security,
                        Some(rules.min_security.into()),
                        Some(rules.max_security.into()),
                    ));
                }
                return Err(issue("barcode.pdf417_columns", message).value(
                    Unit::Columns,
                    columns,
                    Some(i64::from(!rules.automatic_at_bind)),
                    Some(rules.max_columns.into()),
                ));
            }
            if security < rules.min_security {
                return Err(issue(
                    "barcode.pdf417_security",
                    &format!(
                        "EPL2 PDF417 requires security level {}–{}",
                        rules.min_security, rules.max_security
                    ),
                )
                .value(
                    Unit::Level,
                    security,
                    Some(rules.min_security.into()),
                    Some(rules.max_security.into()),
                ));
            }
        }
        if matches!(kind, DataMatrix { rectangular: true }) && !self.supports_rectangle() {
            let name = match self.language {
                Language::Epl => "EPL2",
                Language::Cpcl => "CPCL",
                _ => "DPL",
            };
            return Err(issue(
                "barcode.square_only",
                &format!("{name} Data Matrix requires a square symbol"),
            )
            .fixed());
        }
        self.place_checked(kind, ink, module)
    }

    pub(super) fn command_for(
        self,
        kind: Barcode,
        ink: InkBox,
        p: Placement,
        reverse: bool,
    ) -> DeviceResult<Command> {
        let (head, codec, tail) = match self.language {
            Language::Zpl => zpl(kind, p, reverse),
            Language::Tspl => tspl(kind, p, ink.width, ink.height),
            Language::Epl => epl(kind, p),
            Language::Cpcl => cpcl(kind, p),
            Language::Dpl => dpl(kind, p, self),
        }
        .map_err(|e| {
            DeviceIssue::wrapping("field.writer", e)
                .at(self)
                .symbol(kind)
                .failure()
        })?;
        Ok(Command {
            target: self,
            base_kind: kind.name(),
            head,
            codec,
            tail,
            parameters: kind.parameters(),
        })
    }
}

type Parts = (String, String, &'static str);

fn zpl(kind: Barcode, p: Placement, reverse: bool) -> Result<Parts> {
    let Placement {
        x,
        y,
        module: m,
        angle,
        bar_height: h,
        ..
    } = p;
    let r = ["N", "R", "I", "B"][usize::from(angle / 90)];
    let mut head = format!("^FO{x},{y}");
    if reverse {
        head.push_str("^FR");
    }
    if !kind.matrix() || matches!(kind, Pdf417 { .. }) {
        head.push_str(&format!("^BY{m},3,1"));
    }
    let mut prefix = String::new();
    let code = match kind {
        Code128 => format!("^BC{r},{h},N,N,N,A"),
        Code39 => format!("^B3{r},N,{h},N,N"),
        Ean13 => format!("^BE{r},{h},N,N"),
        Ean8 => format!("^B8{r},{h},N,N"),
        Upca => format!("^BU{r},{h},N,N,Y"),
        Itf => format!("^B2{r},{h},N,N,N"),
        Qr(level) => {
            prefix = format!("{level:?}A,");
            format!("^BY2,3,1^BQN,2,{m}")
        }
        DataMatrix { rectangular } => format!("^BX{r},{m},200,,,,|,{}", 1 + u8::from(rectangular)),
        Pdf417 { columns, security } => {
            let c = if columns == 0 {
                String::new()
            } else {
                columns.to_string()
            };
            format!("^B7{r},{},{security},{c},,N", 3 * m)
        }
        Aztec => format!("^BO{r},{m},N,0,N"),
    };
    Ok((format!("{head}{code}^FH^FD{prefix}"), "zpl".into(), "^FS\n"))
}

fn tspl(kind: Barcode, p: Placement, w: u32, height: u32) -> Result<Parts> {
    let Placement {
        x,
        y,
        module: m,
        angle: r,
        bar_height: h,
        ..
    } = p;
    let (head, codec, tail) = match kind {
        Qr(level) => (
            format!("QRCODE {x},{y},{level:?},{m},A,{r},M2,\""),
            "tspl",
            "\"\r\n",
        ),
        DataMatrix { rectangular } => (
            format!(
                "DMATRIX {x},{y},{w},{height},x{m},r{r},a{},\"",
                u8::from(rectangular)
            ),
            "tspl",
            "\"\r\n",
        ),
        Aztec => (
            format!("AZTEC {x},{y},{r},{m},0,0,0,1,0,"),
            "aztec-count",
            "\r\n",
        ),
        Pdf417 { security, columns } => (
            format!(
                "PDF417 {x},{y},{w},{h},{r},E{security},C{columns},W{m},H{},",
                3 * m
            ),
            "tspl-length",
            "\r\n",
        ),
        _ => {
            let typ = match kind {
                Code128 => "128",
                Code39 => "39",
                Ean13 => "EAN13",
                Ean8 => "EAN8",
                Upca => "UPCA",
                Itf => "25",
                _ => unreachable!(),
            };
            (
                format!("BARCODE {x},{y},\"{typ}\",{h},0,{r},{m},{},\"", m * 3),
                "tspl",
                "\"\r\n",
            )
        }
    };
    Ok((head, codec.into(), tail))
}

fn epl(kind: Barcode, p: Placement) -> Result<Parts> {
    let Placement {
        x,
        y,
        module: m,
        angle,
        bar_height: h,
        ..
    } = p;
    let r = angle / 90;
    let cmd = match kind {
        Qr(level) => format!("b{x},{y},Q,m2,s{m},e{level:?},iA,\""),
        DataMatrix { .. } => format!("b{x},{y},D,h{m},\""),
        Aztec => format!("b{x},{y},A,d{m},\""),
        Pdf417 { columns, security } => {
            format!("b{x},{y},P,x{m},y{},s{security},l{columns},o{r},\"", 3 * m)
        }
        _ => {
            let typ = match kind {
                Code128 => "1",
                Code39 => "3",
                Ean13 => "E30",
                Ean8 => "E80",
                Upca => "UA0",
                Itf => "2",
                _ => unreachable!(),
            };
            format!("B{x},{y},{r},{typ},{m},{},{h},N,\"", m * 3)
        }
    };
    Ok((cmd, "epl".into(), "\"\r\n"))
}

fn cpcl(kind: Barcode, p: Placement) -> Result<Parts> {
    let Placement {
        x,
        y,
        module: m,
        angle,
        bar_height: h,
        ..
    } = p;
    let op = if angle == 0 { "BARCODE" } else { "VBARCODE" };
    let (head, codec, end) = match kind {
        Qr(level) => (
            format!("{op} QR {x} {y} M 2 U {m}\r\n{level:?}A,"),
            "line",
            "\r\nENDQR\r\n",
        ),
        DataMatrix { .. } => (
            format!("{op} DATAMATRIX {x} {y} H {m} S 200\r\n"),
            "dm-line",
            "\r\nENDDATAMATRIX\r\n",
        ),
        Pdf417 { columns, security } => (
            format!(
                "{op} PDF-417 {x} {y} XD {m} YD {} S {security} C {columns}\r\n",
                3 * m
            ),
            "pdf-line",
            "\r\nENDPDF\r\n",
        ),
        Aztec => (
            format!("{op} AZTEC {x} {y} XD {m} EC 0\r\n"),
            "aztec-line",
            "\r\nENDAZTEC\r\n",
        ),
        _ => {
            let typ = match kind {
                Code128 => "128",
                Code39 => "39",
                Ean13 => "EAN13",
                Ean8 => "EAN8",
                Upca => "UPCA",
                Itf => "I2OF5",
                _ => unreachable!(),
            };
            (format!("{op} {typ} {m} 3 {h} {x} {y} "), "line", "\r\n")
        }
    };
    Ok((head, codec.into(), end))
}

fn dpl(kind: Barcode, p: Placement, target: Target) -> Result<Parts> {
    let Placement {
        x,
        y,
        module: m,
        angle,
        bar_height: h,
        ..
    } = p;
    let (typ, c, d, bar_h, options, codec) = match kind {
        Qr(level) => ("W1D", m, m, 0, format!("{level:?}A,"), "line".to_owned()),
        Aztec => ("W1f", m, m, 0, String::new(), "dpl-aztec".into()),
        DataMatrix { .. } => ("W1C", m, m, 0, String::new(), "count4:2006000000".into()),
        Pdf417 { columns, security } => {
            let dots = (m * target.dpmm + 4) / 8;
            (
                "Z",
                m,
                target.units(3 * dots, 8).max(1),
                0,
                String::new(),
                format!("count4:F{security}0000{columns:02}"),
            )
        }
        _ => {
            let typ = match kind {
                Code128 => "e",
                Code39 => "a",
                Ean13 => "f",
                Ean8 => "g",
                Upca => "b",
                Itf => "d",
                _ => unreachable!(),
            };
            let wide = if matches!(kind, Code39 | Itf) {
                m * 3
            } else {
                m
            };
            (typ, wide, m, h, String::new(), "line".into())
        }
    };
    let mult = |n: u32| char::from_digit(n, 36).unwrap().to_ascii_uppercase();
    Ok((
        format!(
            "{}{typ}{}{}{bar_h:03}{y:04}{x:04}{options}",
            1 + angle / 90,
            mult(c),
            mult(d)
        ),
        codec,
        "\r",
    ))
}
