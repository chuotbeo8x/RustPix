use quick_xml::errors::Error;
use quick_xml::events::{BytesText, Event};
use quick_xml::reader::Reader;

/// XML reader that returns each run of text as one event.
///
/// `quick-xml` splits text at every `&name;`. The SVG code needs the whole run, still escaped,
/// because a stylesheet or a label only makes sense in one piece.
pub(crate) struct XmlReader<'a> {
    inner: Reader<&'a [u8]>,
    pending: Option<Event<'a>>,
}

impl<'a> XmlReader<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let mut inner = Reader::from_str(text);
        // Drawing tools sometimes write a bare `&`. Keep reading such files.
        inner.config_mut().allow_dangling_amp = true;
        Self {
            inner,
            pending: None,
        }
    }

    pub(crate) fn read_event(&mut self) -> Result<Event<'a>, Error> {
        let first = match self.pending.take() {
            Some(event) => event,
            None => self.inner.read_event()?,
        };
        let mut text = match first {
            Event::Text(e) => e.into_inner(),
            Event::GeneralRef(e) => format!("&{};", &*e).into(),
            other => return Ok(other),
        };
        loop {
            match self.inner.read_event()? {
                Event::Text(e) => text.to_mut().push_str(&e),
                Event::GeneralRef(e) => {
                    let text = text.to_mut();
                    text.push('&');
                    text.push_str(&e);
                    text.push(';');
                }
                other => {
                    self.pending = Some(other);
                    return Ok(Event::Text(BytesText::from_escaped(text)));
                }
            }
        }
    }

    pub(crate) fn error_position(&self) -> u64 {
        self.inner.error_position()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(xml: &str) -> Vec<String> {
        let mut reader = XmlReader::new(xml);
        let mut out = Vec::new();
        loop {
            match reader.read_event().unwrap() {
                Event::Eof => return out,
                Event::Text(e) => out.push(e.to_string()),
                _ => {}
            }
        }
    }

    #[test]
    fn keeps_a_text_run_with_references_in_one_event() {
        assert_eq!(
            texts("<t>&lt;a &amp; b&#38;&custom;</t><t>c</t>"),
            ["&lt;a &amp; b&#38;&custom;", "c"]
        );
    }

    #[test]
    fn accepts_a_bare_ampersand() {
        assert_eq!(texts("<t>a & b &amp; c</t>"), ["a & b &amp; c"]);
    }
}
