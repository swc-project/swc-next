use super::*;
use crate::Doc;
use swc_next_formatter_host::protocol::encode_print_options;

struct Words;

impl FormatterPlugin for Words {
    const NAME: &'static str = "words";
    const EXTENSIONS: &'static [&'static str] = &["words"];
    type Options = bool;

    fn decode_options(&self, bytes: &[u8]) -> Result<bool, PluginError> {
        match bytes {
            [1] => Ok(true),
            _ => Err(PluginError::new(0..0, "invalid option")),
        }
    }

    fn format<'a>(
        &self,
        ctx: PluginContext<'a, '_>,
        source: &'a str,
        uppercase: &bool,
    ) -> Result<Doc<'a>, PluginError> {
        assert_eq!(ctx.path, "file.words");
        assert_eq!(ctx.format.print_options().line_width, 42);
        if source.starts_with('!') {
            return Err(PluginError::new(0..1, "unexpected punctuation"));
        }
        let mut writer = ctx.writer();
        if *uppercase {
            writer.text(source.to_uppercase());
        } else {
            writer.text(source);
        }
        Ok(writer.finish())
    }
}

fn guest() -> Guest {
    let layout = PrintOptions {
        line_width: 42,
        ..Default::default()
    };
    let mut guest = Guest::default();
    guest.bytes.extend(encode_print_options(layout));
    guest.register_config(1);
    guest
}

fn format(guest: &mut Guest, source: &str, overrides: &[u8]) -> Result<String, PluginError> {
    if !overrides.is_empty() {
        guest.bytes = overrides.to_vec();
        guest.set_override_config();
    }
    guest.bytes = b"file.words".to_vec();
    guest.set_file_path();
    guest.bytes = source.as_bytes().to_vec();
    assert_eq!(guest.format(1, &Words), guest.bytes.len());
    if let Some(error) = PluginError::decode(source, &guest.bytes) {
        return Err(error);
    }
    let session = FormatSession::default();
    let doc = session.decode(&guest.bytes).unwrap();
    Ok(doc.print(session.print_options()))
}

#[test]
fn requests() {
    let mut guest = guest();
    let output = format(&mut guest, "λ", &[1]).unwrap();
    assert_eq!(output, "Λ");

    let output = format(&mut guest, "λ", &[]).unwrap();
    assert_eq!(output, "λ");

    let error = format(&mut guest, "!word", &[]).unwrap_err();
    assert_eq!(error.range, 0..1);

    let error = format(&mut guest, "word", &[2]).unwrap_err();
    assert_eq!(error.range, 0..0);

    let output = format(&mut guest, "", &[]).unwrap();
    assert!(output.is_empty());
}

#[test]
fn registration() {
    let mut guest = guest();
    let len = guest.info(&Words);
    let info: serde_json::Value = serde_json::from_slice(&guest.bytes[..len]).unwrap();
    assert_eq!(info["name"], "words");
    assert_eq!(info["fileExtensions"][0], "words");

    guest.bytes.clear();
    guest.register_config(1);
    assert!(format(&mut guest, "word", &[]).is_err());
}
