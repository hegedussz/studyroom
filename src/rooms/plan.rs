//! Az alaprajz SVG-részletének ellenőrzése.
//!
//! A rajz escape-elés nélkül kerül minden foglaló oldalára, ezért csak az itt
//! felsorolt elemek és attribútumok maradhatnak benne, és a kimenet mindig a
//! feldolgozott értékekből épül fel újra.

pub const WIDTH: f32 = 720.0;
pub const HEIGHT: f32 = 400.0;

/// Új terem alaprajza: a külső fal.
pub const EMPTY_PLAN: &str =
    r#"<rect x="10" y="10" width="700" height="380" rx="6" class="wall"/>"#;

const MAX_LENGTH: usize = 20_000;
const CLASSES: [&str; 4] = ["wall", "window", "zone", "table"];

fn attributes(element: &str) -> Option<&'static [&'static str]> {
    match element {
        "rect" => Some(&["x", "y", "width", "height", "rx"]),
        "line" => Some(&["x1", "y1", "x2", "y2"]),
        "circle" => Some(&["cx", "cy", "r"]),
        "text" => Some(&["x", "y"]),
        _ => None,
    }
}

/// Soronként egy elem; a hiba szövege a felhasználónak szól.
pub fn sanitize(input: &str) -> Result<String, String> {
    if input.len() > MAX_LENGTH {
        return Err("Az alaprajz túl hosszú.".into());
    }
    let mut out = Vec::new();
    let mut rest = input.trim_start();
    while !rest.is_empty() {
        let (element, tail) = element(rest)?;
        out.push(element);
        rest = tail.trim_start();
    }
    Ok(out.join("\n"))
}

fn element(input: &str) -> Result<(String, &str), String> {
    let rest = input
        .strip_prefix('<')
        .ok_or("Az alaprajzban elemen kívüli szöveg van. Felirathoz használd a <text> elemet.")?;
    let (name, mut rest) = word(rest);
    let allowed = attributes(name).ok_or_else(|| {
        format!(
            "Az alaprajzban nem használható elem: <{name}>. Használható: rect, line, circle, text."
        )
    })?;

    let mut out = format!("<{name}");
    let mut seen = Vec::new();
    let closed = loop {
        rest = rest.trim_start();
        if let Some(tail) = rest.strip_prefix("/>") {
            rest = tail;
            break true;
        }
        if let Some(tail) = rest.strip_prefix('>') {
            rest = tail;
            break false;
        }
        let (attribute, tail) = word(rest);
        let (value, tail) = tail
            .strip_prefix("=\"")
            .and_then(|t| t.split_once('"'))
            .ok_or_else(|| format!("Hibás attribútum az alaprajz <{name}> elemében."))?;
        let valid = if attribute == "class" {
            CLASSES.contains(&value)
        } else {
            allowed.contains(&attribute)
                && value.parse::<f32>().is_ok_and(|v| v.abs() <= 2.0 * WIDTH)
        };
        if !valid || seen.contains(&attribute) {
            return Err(format!(
                "Az alaprajz <{name}> elemében nem megengedett: {attribute}=\"{value}\"."
            ));
        }
        seen.push(attribute);
        out.push_str(&format!(" {attribute}=\"{value}\""));
        rest = tail;
    };
    if closed {
        return Ok((out + "/>", rest));
    }

    let (content, tail) = rest
        .split_once(&format!("</{name}>"))
        .ok_or_else(|| format!("Az alaprajzban lezáratlan elem van: <{name}>."))?;
    if name != "text" {
        return match content.trim() {
            "" => Ok((out + "/>", tail)),
            _ => Err(format!("Az alaprajz <{name}> elemében nem lehet tartalom.")),
        };
    }
    if content.contains('<') {
        return Err("Az alaprajz <text> elemében csak szöveg lehet.".into());
    }
    Ok((format!("{out}>{}</text>", escape(content)), tail))
}

fn word(input: &str) -> (&str, &str) {
    let end = input
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(input.len());
    input.split_at(end)
}

fn escape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_elements_are_normalised() {
        let plan = "<rect x=\"1\"  y=\"2.5\" class=\"wall\" />\n\n<line x1=\"0\" y1=\"0\" x2=\"9\" y2=\"9\"></line><text x=\"1\" y=\"1\">Wi-Fi & kávé</text>";
        let clean = sanitize(plan).unwrap();
        assert_eq!(
            clean,
            "<rect x=\"1\" y=\"2.5\" class=\"wall\"/>\n<line x1=\"0\" y1=\"0\" x2=\"9\" y2=\"9\"/>\n<text x=\"1\" y=\"1\">Wi-Fi &amp; kávé</text>"
        );
        assert_eq!(sanitize(&clean).unwrap(), clean, "ismételve nem változik");
        assert_eq!(sanitize(" \n").unwrap(), "");
        assert!(sanitize(EMPTY_PLAN).is_ok());
    }

    #[test]
    fn anything_else_is_rejected() {
        for plan in [
            "<script>alert(1)</script>",
            "<rect onclick=\"alert(1)\"/>",
            "<rect x=\"1\" x=\"2\"/>",
            "<rect x=\"NaN\"/>",
            "<rect x=\"javascript:1\"/>",
            "<rect class=\"seat\"/>",
            "<rect style=\"fill:red\"/>",
            "<rect x=1/>",
            "<rect x=\"1\"",
            "<text x=\"1\"><a href=\"//x\">a</a></text>",
            "<text x=\"1\">a",
            "<rect>a</rect>",
            "</g><g>",
            "<!-- x -->",
            "szöveg",
            "<",
        ] {
            assert!(sanitize(plan).is_err(), "{plan}");
        }
    }

    #[test]
    fn escaped_markup_stays_escaped() {
        assert_eq!(
            sanitize("<text>&lt;script&gt;</text>").unwrap(),
            "<text>&lt;script&gt;</text>"
        );
    }
}
