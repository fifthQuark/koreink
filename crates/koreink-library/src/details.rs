// SPDX-License-Identifier: MIT OR Apache-2.0
//! A book's own details, read from the file: title, authors, series, language, year and cover.
//! EPUB from its package document, CBZ from `ComicInfo.xml`; any other format gets its file name
//! as the title (docs/19). Files are never changed.

use std::path::Path;

use crate::xml::{self, Element};
use crate::zip::Zip;

const DC: &str = "http://purl.org/dc/elements/1.1/";
const OPF: &str = "http://www.idpf.org/2007/opf";
const CONTAINER: &str = "urn:oasis:names:tc:opendocument:xmlns:container";

/// Formats Kore Ink lists as books, by file extension.
pub const FORMATS: &[&str] = &[
    "epub", "pdf", "cbz", "cbr", "fb2", "mobi", "azw3", "djvu", "txt", "rtf", "docx", "html", "htm",
];

/// What the book file says about itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Details {
    /// The title, or the file name without its extension.
    pub title: String,
    /// Authors in the file's order.
    pub authors: Vec<String>,
    /// How each author is sorted, such as "Marlowe, Adela", where the file gives it.
    pub author_sort: Vec<Option<String>>,
    /// The book's own series and its number in it.
    pub series: Option<(String, Option<f64>)>,
    /// Language code, such as `en`.
    pub language: Option<String>,
    /// Year published.
    pub year: Option<i32>,
    /// Lower-case file extension.
    pub format: String,
    /// The cover picture and its file extension.
    pub cover: Option<(Vec<u8>, String)>,
}

/// The lower-case extension of `path`, if it is one of [`FORMATS`].
pub fn format_of(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    FORMATS.contains(&ext.as_str()).then_some(ext)
}

/// Read the details of the book at `path`. A file that cannot be read gets its name as the title.
pub fn read(path: &Path) -> Details {
    let format = format_of(path).unwrap_or_default();
    let mut d = match format.as_str() {
        "epub" => epub(path).unwrap_or_default(),
        "cbz" => cbz(path).unwrap_or_default(),
        _ => Details::default(),
    };
    d.format = format;
    if d.title.trim().is_empty() {
        d.title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    d
}

fn open(path: &Path) -> Option<Zip<std::io::BufReader<std::fs::File>>> {
    Zip::new(std::io::BufReader::new(std::fs::File::open(path).ok()?)).ok()
}

fn parse(bytes: &[u8]) -> Option<Element> {
    let text = std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).ok()?;
    xml::parse(text).ok()
}

/// Join a path inside the ZIP to the folder of `base`, with `%` escapes decoded and `..` resolved.
fn join(base: &str, href: &str) -> String {
    let href = href.split('#').next().unwrap_or(href);
    let decoded = percent_decode(href);
    let mut parts: Vec<&str> = base
        .rsplit_once('/')
        .map(|(d, _)| d.split('/').collect())
        .unwrap_or_default();
    for p in decoded.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn year_of(s: &str) -> Option<i32> {
    let digits: String = s.trim().chars().take_while(char::is_ascii_digit).collect();
    if digits.len() == 4 {
        digits.parse().ok()
    } else {
        None
    }
}

fn number(s: &str) -> Option<f64> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
}

fn image_ext(name: &str, media: Option<&str>) -> Option<String> {
    let from_media = media.and_then(|m| match m {
        "image/jpeg" => Some("jpg"),
        "image/png" => Some("png"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        "image/svg+xml" => None,
        _ => None,
    });
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match (from_media, ext.as_deref()) {
        (Some(e), _) => Some(e.to_owned()),
        (None, Some("jpg" | "jpeg")) => Some("jpg".to_owned()),
        (None, Some(e @ ("png" | "gif" | "webp"))) => Some(e.to_owned()),
        _ => None,
    }
}

fn epub(path: &Path) -> Option<Details> {
    let mut zip = open(path)?;
    let container = parse(&zip.read("META-INF/container.xml").ok()?)?;
    let opf_path = container
        .first(CONTAINER, "rootfiles")?
        .all(CONTAINER, "rootfile")
        .find(|r| {
            r.attr("media-type")
                .is_none_or(|m| m == "application/oebps-package+xml")
        })?
        .attr("full-path")?
        .to_owned();
    let package = parse(&zip.read(&opf_path).ok()?)?;
    let metadata = package.first(OPF, "metadata")?;
    let mut d = Details::default();

    // `refines` metas: property values for an element with that id.
    let refines = |id: &str, property: &str| -> Option<String> {
        metadata
            .all(OPF, "meta")
            .find(|m| {
                m.attr("refines")
                    .is_some_and(|r| r.strip_prefix('#') == Some(id))
                    && m.attr("property") == Some(property)
            })
            .map(Element::text)
            .filter(|t| !t.is_empty())
    };

    let titles: Vec<&Element> = metadata.all(DC, "title").collect();
    let main = titles
        .iter()
        .find(|t| {
            t.attr("id")
                .is_some_and(|id| refines(id, "title-type").as_deref() == Some("main"))
        })
        .or_else(|| titles.first());
    d.title = main.map(|t| t.text()).unwrap_or_default();

    for c in metadata.all(DC, "creator") {
        let role = c
            .attr_ns(OPF, "role")
            .map(str::to_owned)
            .or_else(|| c.attr("id").and_then(|id| refines(id, "role")));
        if role.as_deref().is_some_and(|r| r != "aut") {
            continue;
        }
        let name = c.text();
        if name.is_empty() {
            continue;
        }
        let sort = c
            .attr_ns(OPF, "file-as")
            .map(str::to_owned)
            .or_else(|| c.attr("id").and_then(|id| refines(id, "file-as")))
            .filter(|s| !s.trim().is_empty());
        d.authors.push(name);
        d.author_sort.push(sort);
    }

    d.language = metadata
        .first(DC, "language")
        .map(Element::text)
        .filter(|l| !l.is_empty());
    d.year = metadata.all(DC, "date").find_map(|e| year_of(&e.text()));

    // Series: EPUB 3 first, then calibre's.
    let epub3 = metadata.all(OPF, "meta").find_map(|m| {
        if m.attr("property") != Some("belongs-to-collection") {
            return None;
        }
        let id = m.attr("id")?;
        if refines(id, "collection-type").as_deref() != Some("series") {
            return None;
        }
        let name = m.text();
        (!name.is_empty()).then(|| (name, refines(id, "group-position").and_then(|p| number(&p))))
    });
    let calibre = || {
        let meta = |n: &str| {
            metadata
                .all(OPF, "meta")
                .find(|m| m.attr("name") == Some(n))
                .and_then(|m| m.attr("content"))
                .map(str::trim)
        };
        let name = meta("calibre:series").filter(|s| !s.is_empty())?;
        Some((
            name.to_owned(),
            meta("calibre:series_index").and_then(number),
        ))
    };
    d.series = epub3.or_else(calibre);

    // Cover: EPUB 3 `cover-image`, then EPUB 2's `<meta name="cover">`.
    let manifest = package.first(OPF, "manifest");
    let items: Vec<&Element> = manifest
        .map(|m| m.all(OPF, "item").collect())
        .unwrap_or_default();
    let cover_id = metadata
        .all(OPF, "meta")
        .find(|m| m.attr("name") == Some("cover"))
        .and_then(|m| m.attr("content"));
    let cover = items
        .iter()
        .find(|i| {
            i.attr("properties")
                .is_some_and(|p| p.split_whitespace().any(|w| w == "cover-image"))
        })
        .or_else(|| {
            items
                .iter()
                .find(|i| cover_id.is_some() && i.attr("id") == cover_id)
        })
        .filter(|i| {
            i.attr("media-type")
                .is_some_and(|m| m.starts_with("image/"))
        });
    if let Some(item) = cover
        && let Some(href) = item.attr("href")
    {
        let name = join(&opf_path, href);
        if let Some(ext) = image_ext(&name, item.attr("media-type"))
            && let Ok(bytes) = zip.read(&name)
        {
            d.cover = Some((bytes, ext));
        }
    }
    // A book that names no cover picture, or names one that is not a plain picture, such as
    // an SVG: the picture on its cover page (D85).
    if d.cover.is_none() {
        let mut pages: Vec<(String, bool)> = Vec::new();
        if let Some(item) = cover
            && let Some(href) = item.attr("href")
        {
            pages.push((join(&opf_path, href), false));
        }
        let guide = package
            .first(OPF, "guide")
            .and_then(|g| {
                g.all(OPF, "reference")
                    .find(|r| r.attr("type") == Some("cover"))
            })
            .and_then(|r| r.attr("href"));
        if let Some(href) = guide {
            pages.push((join(&opf_path, href), false));
        }
        let first = package
            .first(OPF, "spine")
            .and_then(|s| s.all(OPF, "itemref").next())
            .and_then(|r| r.attr("idref"))
            .and_then(|id| items.iter().find(|i| i.attr("id") == Some(id)))
            .and_then(|i| i.attr("href"));
        if let Some(href) = first {
            // The first page only counts as a cover page when it is mostly a picture.
            pages.push((join(&opf_path, href), true));
        }
        d.cover = pages
            .into_iter()
            .find_map(|(page, first)| picture_on_page(&mut zip, &page, first));
    }
    Some(d)
}

/// Longest text a first page may have and still be taken for a cover page.
const COVER_PAGE_WORDS: usize = 200;

/// The first plain picture on an XHTML or SVG page: an `img`, or an SVG `image`.
fn picture_on_page(
    zip: &mut Zip<std::io::BufReader<std::fs::File>>,
    page: &str,
    only_if_little_text: bool,
) -> Option<(Vec<u8>, String)> {
    let doc = parse(&zip.read(page).ok()?)?;
    if only_if_little_text && doc.text().len() > COVER_PAGE_WORDS {
        return None;
    }
    let href = first_picture(&doc)?;
    let name = join(page, href);
    let ext = image_ext(&name, None)?;
    let bytes = zip.read(&name).ok()?;
    Some((bytes, ext))
}

fn first_picture(e: &Element) -> Option<&str> {
    const XLINK: &str = "http://www.w3.org/1999/xlink";
    let here = match e.name.as_str() {
        "img" => e.attr("src"),
        "image" => e.attr_ns(XLINK, "href").or_else(|| e.attr("href")),
        _ => None,
    };
    here.filter(|h| !h.starts_with("data:"))
        .or_else(|| e.elements().find_map(first_picture))
}

fn cbz(path: &Path) -> Option<Details> {
    let mut zip = open(path)?;
    let mut d = Details::default();
    let info_name = zip
        .names()
        .find(|n| n.eq_ignore_ascii_case("ComicInfo.xml"))
        .map(str::to_owned);
    if let Some(info) = info_name
        .and_then(|n| zip.read(&n).ok())
        .and_then(|b| parse(&b))
    {
        let field = |n: &str| {
            info.elements()
                .find(|e| e.name == n)
                .map(Element::text)
                .filter(|t| !t.is_empty())
        };
        d.title = field("Title").unwrap_or_default();
        for w in field("Writer").unwrap_or_default().split(',') {
            let w = w.trim();
            if !w.is_empty() {
                d.authors.push(w.to_owned());
                d.author_sort.push(None);
            }
        }
        d.series = field("Series").map(|s| (s, field("Number").and_then(|n| number(&n))));
        d.language = field("LanguageISO");
        d.year = field("Year").and_then(|y| year_of(&y));
    }
    let mut pages: Vec<String> = zip
        .names()
        .filter(|n| {
            !n.ends_with('/')
                && !n.split('/').any(|p| p.starts_with('.') || p == "__MACOSX")
                && image_ext(n, None).is_some()
        })
        .map(str::to_owned)
        .collect();
    pages.sort();
    if let Some(first) = pages.first()
        && let Some(ext) = image_ext(first, None)
        && let Ok(bytes) = zip.read(first)
    {
        d.cover = Some((bytes, ext));
    }
    Some(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::tests::make;

    fn temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("koreink-details-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join(name);
        let _ = std::fs::write(&p, bytes);
        p
    }

    const CONTAINER_XML: &[u8] = br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

    #[test]
    fn epub3_details() {
        let opf = br##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
 <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title id="sub">A subtitle</dc:title>
  <dc:title id="t">The Harbor Clock</dc:title>
  <meta refines="#t" property="title-type">main</meta>
  <meta refines="#sub" property="title-type">subtitle</meta>
  <dc:creator id="a1">Adela Marlowe</dc:creator>
  <meta refines="#a1" property="file-as">Marlowe, Adela</meta>
  <dc:creator id="ill">Some Illustrator</dc:creator>
  <meta refines="#ill" property="role" scheme="marc:relators">ill</meta>
  <dc:language>en</dc:language>
  <dc:date>2019-04-01</dc:date>
  <meta property="belongs-to-collection" id="c1">Harbor Tales</meta>
  <meta refines="#c1" property="collection-type">series</meta>
  <meta refines="#c1" property="group-position">2.5</meta>
 </metadata>
 <manifest>
  <item id="cov" href="images/my%20cover.jpg" media-type="image/jpeg" properties="cover-image"/>
 </manifest>
</package>"##;
        let p = temp(
            "harbor.epub",
            &make(&[
                ("mimetype", b"application/epub+zip", false),
                ("META-INF/container.xml", CONTAINER_XML, true),
                ("OEBPS/content.opf", opf, true),
                ("OEBPS/images/my cover.jpg", b"JPEGDATA", false),
            ]),
        );
        let d = read(&p);
        assert_eq!(d.title, "The Harbor Clock");
        assert_eq!(d.authors, vec!["Adela Marlowe".to_owned()]);
        assert_eq!(d.author_sort, vec![Some("Marlowe, Adela".to_owned())]);
        assert_eq!(d.series, Some(("Harbor Tales".to_owned(), Some(2.5))));
        assert_eq!(d.language.as_deref(), Some("en"));
        assert_eq!(d.year, Some(2019));
        assert_eq!(d.format, "epub");
        assert_eq!(d.cover, Some((b"JPEGDATA".to_vec(), "jpg".to_owned())));
    }

    #[test]
    fn epub2_with_calibre_series() {
        let opf = br#"<package xmlns="http://www.idpf.org/2007/opf" xmlns:opf="http://www.idpf.org/2007/opf" version="2.0">
 <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>Salt Road</dc:title>
  <dc:creator opf:role="aut" opf:file-as="Ito, Ken">Ken Ito</dc:creator>
  <dc:creator opf:role="aut">Mira Sol</dc:creator>
  <meta name="calibre:series" content="Roads"/>
  <meta name="calibre:series_index" content="3"/>
  <meta name="cover" content="c"/>
 </metadata>
 <manifest><item id="c" href="../cover.png" media-type="image/png"/></manifest>
</package>"#;
        let p = temp(
            "salt.epub",
            &make(&[
                ("META-INF/container.xml", CONTAINER_XML, false),
                ("OEBPS/content.opf", opf, false),
                ("cover.png", b"PNG", false),
            ]),
        );
        let d = read(&p);
        assert_eq!(d.title, "Salt Road");
        assert_eq!(d.authors, vec!["Ken Ito".to_owned(), "Mira Sol".to_owned()]);
        assert_eq!(d.author_sort, vec![Some("Ito, Ken".to_owned()), None]);
        assert_eq!(d.series, Some(("Roads".to_owned(), Some(3.0))));
        assert_eq!(d.cover, Some((b"PNG".to_vec(), "png".to_owned())));
    }

    #[test]
    fn cbz_and_other_files() {
        let info = br#"<?xml version="1.0"?><ComicInfo><Title>Paper Birds</Title><Series>Birds</Series><Number>1</Number><Writer>A, B</Writer><Year>2021</Year></ComicInfo>"#;
        let p = temp(
            "birds.cbz",
            &make(&[
                ("ComicInfo.xml", info, false),
                ("p02.png", b"2", false),
                ("p01.jpg", b"1", false),
                ("__MACOSX/._p00.jpg", b"x", false),
            ]),
        );
        let d = read(&p);
        assert_eq!(d.title, "Paper Birds");
        assert_eq!(d.authors, vec!["A".to_owned(), "B".to_owned()]);
        assert_eq!(d.series, Some(("Birds".to_owned(), Some(1.0))));
        assert_eq!(d.year, Some(2021));
        assert_eq!(d.cover, Some((b"1".to_vec(), "jpg".to_owned())));

        let p = temp("Field Notes.pdf", b"%PDF-1.4");
        let d = read(&p);
        assert_eq!(
            (d.title.as_str(), d.format.as_str()),
            ("Field Notes", "pdf")
        );
        // A broken EPUB still gets a title from its name.
        let p = temp("North Light.epub", b"not a zip");
        assert_eq!(read(&p).title, "North Light");
        assert_eq!(format_of(Path::new("x.EPUB")).as_deref(), Some("epub"));
        assert_eq!(format_of(Path::new("x.zip")), None);
    }

    #[test]
    fn a_cover_page_picture_is_found_when_none_is_named() {
        let opf = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0">
 <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>T</dc:title>
  <meta name="cover" content="svgc"/></metadata>
 <manifest>
  <item id="svgc" href="cover.svg" media-type="image/svg+xml"/>
  <item id="p" href="text/title.xhtml" media-type="application/xhtml+xml"/>
 </manifest>
 <spine><itemref idref="p"/></spine>
</package>"#;
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><image xlink:href="images/c.jpg"/></svg>"#;
        let path = temp(
            "svgcover.epub",
            &make(&[
                ("mimetype", b"application/epub+zip", false),
                ("META-INF/container.xml", CONTAINER_XML, true),
                ("OEBPS/content.opf", opf.as_bytes(), true),
                ("OEBPS/cover.svg", svg.as_bytes(), true),
                ("OEBPS/images/c.jpg", b"JPEG", false),
            ]),
        );
        let d = read(&path);
        assert_eq!(d.cover, Some((b"JPEG".to_vec(), "jpg".to_owned())));
    }

    #[test]
    fn a_first_page_that_is_mostly_a_picture_gives_the_cover() {
        let opf = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0">
 <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>T</dc:title></metadata>
 <manifest>
  <item id="p" href="titlepage.xhtml" media-type="application/xhtml+xml"/>
  <item id="q" href="ch1.xhtml" media-type="application/xhtml+xml"/>
 </manifest>
 <spine><itemref idref="p"/><itemref idref="q"/></spine>
</package>"#;
        let page = r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><div><svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 600 800"><image width="600" height="800" xlink:href="cover.png"/></svg></div></body></html>"#;
        let path = temp(
            "firstpage.epub",
            &make(&[
                ("mimetype", b"application/epub+zip", false),
                ("META-INF/container.xml", CONTAINER_XML, true),
                ("OEBPS/content.opf", opf.as_bytes(), true),
                ("OEBPS/titlepage.xhtml", page.as_bytes(), true),
                ("OEBPS/cover.png", b"PNG", false),
            ]),
        );
        assert_eq!(read(&path).cover, Some((b"PNG".to_vec(), "png".to_owned())));

        // A first page full of words is a chapter, and its picture is not the cover.
        let long = format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>{}</p><img src="cover.png"/></body></html>"#,
            "Words. ".repeat(60)
        );
        let path = temp(
            "chapterfirst.epub",
            &make(&[
                ("mimetype", b"application/epub+zip", false),
                ("META-INF/container.xml", CONTAINER_XML, true),
                ("OEBPS/content.opf", opf.as_bytes(), true),
                ("OEBPS/titlepage.xhtml", long.as_bytes(), true),
                ("OEBPS/cover.png", b"PNG", false),
            ]),
        );
        assert_eq!(read(&path).cover, None);
    }

    #[test]
    fn joining_paths() {
        assert_eq!(
            join("OEBPS/content.opf", "images/a.jpg"),
            "OEBPS/images/a.jpg"
        );
        assert_eq!(join("OEBPS/content.opf", "../a%20b.jpg#x"), "a b.jpg");
        assert_eq!(join("content.opf", "a.jpg"), "a.jpg");
    }
}
