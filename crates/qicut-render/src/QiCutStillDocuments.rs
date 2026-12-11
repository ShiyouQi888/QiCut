//! Native PDF and PowerPoint packaging for QiCut timeline still sequences.

use std::{
    fs::File,
    io::{BufWriter, Seek, Write, copy},
    path::{Path, PathBuf},
};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::QiCutRenderError;

const QICUT_PPTX_LONG_EDGE_EMU: f64 = 12_192_000.0;
const QICUT_PPTX_MIN_EDGE_EMU: f64 = 914_400.0;
const QICUT_PPTX_MAX_EDGE_EMU: f64 = 51_206_400.0;
const QICUT_OOXML_NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
const QICUT_XML_HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const QICUT_REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const QICUT_CONTENT_TYPE_PREFIX: &str = "application/vnd.openxmlformats-officedocument";
const QICUT_GROUP_SHAPES: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";
const QICUT_COLOR_MAP: &str = "<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>";

/// Create a multipage PDF whose page dimensions follow the exported still geometry.
pub(super) fn qicut_write_pdf(
    output: &Path,
    pages: &[(PathBuf, u64)],
    width: u32,
    height: u32,
    title: &str,
) -> Result<(), QiCutRenderError> {
    if pages.is_empty() || width == 0 || height == 0 {
        return Err(QiCutRenderError::StillDocument(
            "PDF needs at least one non-empty page".to_owned(),
        ));
    }

    let file = File::create(output)?;
    let mut writer = BufWriter::new(file);
    writer.write_all(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n")?;
    let object_count = pages
        .len()
        .checked_mul(3)
        .and_then(|count| count.checked_add(3))
        .ok_or_else(|| QiCutRenderError::StillDocument("PDF page count overflow".to_owned()))?;
    let mut offsets = vec![0_u64; object_count + 1];

    offsets[1] = writer.stream_position()?;
    writer.write_all(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")?;

    offsets[2] = writer.stream_position()?;
    write!(
        writer,
        "2 0 obj\n<< /Type /Pages /Count {} /Kids [",
        pages.len()
    )?;
    for index in 0..pages.len() {
        write!(writer, "{} 0 R ", 4 + index * 3)?;
    }
    writer.write_all(b"] >>\nendobj\n")?;

    offsets[3] = writer.stream_position()?;
    writeln!(
        writer,
        "3 0 obj\n<< /Title {} /Creator <FEFF0051006900430075007400> /Producer <FEFF0051006900430075007400> >>\nendobj",
        qicut_pdf_utf16_hex(title)
    )?;

    let page_width = f64::from(width) * 0.75;
    let page_height = f64::from(height) * 0.75;
    for (index, (image_path, _)) in pages.iter().enumerate() {
        let page_object = 4 + index * 3;
        let content_object = page_object + 1;
        let image_object = page_object + 2;
        let image_len = std::fs::metadata(image_path)?.len();
        if image_len == 0 {
            return Err(QiCutRenderError::StillDocument(format!(
                "PDF page {} has an empty JPEG",
                index + 1
            )));
        }

        offsets[page_object] = writer.stream_position()?;
        writeln!(
            writer,
            "{page_object} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_width:.3} {page_height:.3}] /Resources << /XObject << /Im0 {image_object} 0 R >> >> /Contents {content_object} 0 R >>\nendobj"
        )?;

        let content = format!("q\n{page_width:.3} 0 0 {page_height:.3} 0 0 cm\n/Im0 Do\nQ\n");
        offsets[content_object] = writer.stream_position()?;
        writeln!(
            writer,
            "{content_object} 0 obj\n<< /Length {} >>\nstream",
            content.len()
        )?;
        writer.write_all(content.as_bytes())?;
        writer.write_all(b"endstream\nendobj\n")?;

        offsets[image_object] = writer.stream_position()?;
        writeln!(
            writer,
            "{image_object} 0 obj\n<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {image_len} >>\nstream"
        )?;
        let mut image = File::open(image_path)?;
        copy(&mut image, &mut writer)?;
        writer.write_all(b"\nendstream\nendobj\n")?;
    }

    let xref_offset = writer.stream_position()?;
    if xref_offset > 9_999_999_999 {
        return Err(QiCutRenderError::StillDocument(
            "PDF exceeds the classic cross-reference table limit".to_owned(),
        ));
    }
    writeln!(writer, "xref\n0 {}", object_count + 1)?;
    writer.write_all(b"0000000000 65535 f \n")?;
    for offset in offsets.iter().skip(1) {
        if *offset > 9_999_999_999 {
            return Err(QiCutRenderError::StillDocument(
                "PDF object exceeds the classic cross-reference table limit".to_owned(),
            ));
        }
        writeln!(writer, "{offset:010} 00000 n ")?;
    }
    writeln!(
        writer,
        "trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref_offset}\n%%EOF",
        object_count + 1
    )?;
    writer.flush()?;
    Ok(())
}

/// Create an editable OOXML presentation with one full-bleed JPEG and timestamp note per slide.
pub(super) fn qicut_write_pptx(
    output: &Path,
    pages: &[(PathBuf, u64)],
    width: u32,
    height: u32,
    title: &str,
) -> Result<(), QiCutRenderError> {
    if pages.is_empty() || width == 0 || height == 0 {
        return Err(QiCutRenderError::StillDocument(
            "PPTX needs at least one non-empty slide".to_owned(),
        ));
    }
    let width_ratio = f64::from(width) / f64::from(height);
    let (slide_width, slide_height) = if width >= height {
        (
            QICUT_PPTX_LONG_EDGE_EMU,
            QICUT_PPTX_LONG_EDGE_EMU / width_ratio,
        )
    } else {
        (
            QICUT_PPTX_LONG_EDGE_EMU * width_ratio,
            QICUT_PPTX_LONG_EDGE_EMU,
        )
    };
    let slide_width = qicut_clamp_emu(slide_width);
    let slide_height = qicut_clamp_emu(slide_height);
    let note_width = 6_858_000_u64;
    let note_height = 9_144_000_u64;
    let note_image_width = note_width - 2 * 685_800;
    let note_image_height =
        (note_image_width as f64 * slide_height as f64 / slide_width as f64).round() as u64;
    let note_body_y = 685_800 + note_image_height + 457_200;
    let note_body_height =
        914_400_u64.max(note_height.saturating_sub(note_image_height + 2 * 685_800 + 457_200));

    let file = File::create(output)?;
    let mut archive = ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let now = qicut_utc_timestamp();
    let escaped_title = qicut_xml_escape(title);
    let page_overrides = pages
        .iter()
        .enumerate()
        .map(|(index, _)| {
            let number = index + 1;
            format!(
                "<Override PartName=\"/ppt/slides/slide{number}.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.presentationml.slide+xml\"/><Override PartName=\"/ppt/notesSlides/notesSlide{number}.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.presentationml.notesSlide+xml\"/>"
            )
        })
        .collect::<String>();
    let types = format!(
        "{QICUT_XML_HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.presentationml.presentation.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.presentationml.slideMaster+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.presentationml.slideLayout+xml\"/><Override PartName=\"/ppt/notesMasters/notesMaster1.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.presentationml.notesMaster+xml\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.theme+xml\"/><Override PartName=\"/ppt/theme/theme2.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.theme+xml\"/><Override PartName=\"/ppt/presProps.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.presentationml.presProps+xml\"/><Override PartName=\"/ppt/viewProps.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.presentationml.viewProps+xml\"/><Override PartName=\"/ppt/tableStyles.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.presentationml.tableStyles+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/><Override PartName=\"/docProps/app.xml\" ContentType=\"{QICUT_CONTENT_TYPE_PREFIX}.extended-properties+xml\"/>{page_overrides}</Types>"
    );
    qicut_write_xml_part(&mut archive, "[Content_Types].xml", &types, stored)?;
    qicut_write_xml_part(
        &mut archive,
        "_rels/.rels",
        &qicut_relationships(&[
            ("rId1", "officeDocument", "ppt/presentation.xml"),
            (
                "rId2",
                "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties",
                "docProps/core.xml",
            ),
            ("rId3", "extended-properties", "docProps/app.xml"),
        ]),
        stored,
    )?;
    qicut_write_xml_part(
        &mut archive,
        "docProps/core.xml",
        &format!(
            "{QICUT_XML_HEAD}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{escaped_title}</dc:title><dc:creator>QiCut</dc:creator><dcterms:created xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:modified></cp:coreProperties>"
        ),
        stored,
    )?;
    qicut_write_xml_part(
        &mut archive,
        "docProps/app.xml",
        &format!(
            "{QICUT_XML_HEAD}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>QiCut</Application><Slides>{}</Slides><Notes>{}</Notes></Properties>",
            pages.len(),
            pages.len()
        ),
        stored,
    )?;

    let slide_ids = pages
        .iter()
        .enumerate()
        .map(|(index, _)| {
            format!(
                "<p:sldId id=\"{}\" r:id=\"rId{}\"/>",
                256 + index,
                10 + index
            )
        })
        .collect::<String>();
    let mut presentation_rels = vec![
        (
            "rId1".to_owned(),
            "slideMaster".to_owned(),
            "slideMasters/slideMaster1.xml".to_owned(),
        ),
        (
            "rId2".to_owned(),
            "notesMaster".to_owned(),
            "notesMasters/notesMaster1.xml".to_owned(),
        ),
        (
            "rId3".to_owned(),
            "theme".to_owned(),
            "theme/theme1.xml".to_owned(),
        ),
        (
            "rId4".to_owned(),
            "presProps".to_owned(),
            "presProps.xml".to_owned(),
        ),
        (
            "rId5".to_owned(),
            "viewProps".to_owned(),
            "viewProps.xml".to_owned(),
        ),
        (
            "rId6".to_owned(),
            "tableStyles".to_owned(),
            "tableStyles.xml".to_owned(),
        ),
    ];
    presentation_rels.extend(pages.iter().enumerate().map(|(index, _)| {
        (
            format!("rId{}", 10 + index),
            "slide".to_owned(),
            format!("slides/slide{}.xml", index + 1),
        )
    }));
    qicut_write_xml_part(
        &mut archive,
        "ppt/presentation.xml",
        &format!(
            "{QICUT_XML_HEAD}<p:presentation {QICUT_OOXML_NS} saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id=\"rId2\"/></p:notesMasterIdLst><p:sldIdLst>{slide_ids}</p:sldIdLst><p:sldSz cx=\"{slide_width}\" cy=\"{slide_height}\"/><p:notesSz cx=\"{note_width}\" cy=\"{note_height}\"/></p:presentation>"
        ),
        stored,
    )?;
    qicut_write_xml_part(
        &mut archive,
        "ppt/_rels/presentation.xml.rels",
        &qicut_relationships_owned(&presentation_rels),
        stored,
    )?;
    qicut_write_xml_part(
        &mut archive,
        "ppt/presProps.xml",
        &format!("{QICUT_XML_HEAD}<p:presentationPr {QICUT_OOXML_NS}/>"),
        stored,
    )?;
    qicut_write_xml_part(
        &mut archive,
        "ppt/viewProps.xml",
        &format!(
            "{QICUT_XML_HEAD}<p:viewPr {QICUT_OOXML_NS}><p:normalViewPr><p:restoredLeft sz=\"15620\"/><p:restoredTop sz=\"94660\"/></p:normalViewPr><p:gridSpacing cx=\"76200\" cy=\"76200\"/></p:viewPr>"
        ),
        stored,
    )?;
    qicut_write_xml_part(
        &mut archive,
        "ppt/tableStyles.xml",
        &format!(
            "{QICUT_XML_HEAD}<a:tblStyleLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" def=\"{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}\"/>"
        ),
        stored,
    )?;
    let theme = qicut_theme_xml("QiCut");
    qicut_write_xml_part(&mut archive, "ppt/theme/theme1.xml", &theme, stored)?;
    qicut_write_xml_part(&mut archive, "ppt/theme/theme2.xml", &theme, stored)?;
    qicut_write_xml_part(
        &mut archive,
        "ppt/slideMasters/slideMaster1.xml",
        &format!(
            "{QICUT_XML_HEAD}<p:sldMaster {QICUT_OOXML_NS}><p:cSld><p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg><p:spTree>{QICUT_GROUP_SHAPES}</p:spTree></p:cSld>{QICUT_COLOR_MAP}<p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle/><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>"
        ),
        stored,
    )?;
    qicut_write_xml_part(
        &mut archive,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        &qicut_relationships(&[
            ("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
            ("rId2", "theme", "../theme/theme1.xml"),
        ]),
        stored,
    )?;
    qicut_write_xml_part(
        &mut archive,
        "ppt/slideLayouts/slideLayout1.xml",
        &format!(
            "{QICUT_XML_HEAD}<p:sldLayout {QICUT_OOXML_NS} type=\"blank\" preserve=\"1\"><p:cSld name=\"Blank\"><p:spTree>{QICUT_GROUP_SHAPES}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"
        ),
        stored,
    )?;
    qicut_write_xml_part(
        &mut archive,
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        &qicut_relationships(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]),
        stored,
    )?;
    let note_body = qicut_placeholder(
        3,
        "Notes Placeholder 2",
        "<p:ph type=\"body\" sz=\"quarter\" idx=\"3\"/>",
        Some((685_800, note_body_y, note_image_width, note_body_height)),
        Some(""),
    );
    let note_picture = qicut_placeholder(
        2,
        "Slide Image Placeholder 1",
        "<p:ph type=\"sldImg\" idx=\"2\"/>",
        Some((685_800, 685_800, note_image_width, note_image_height)),
        None,
    );
    qicut_write_xml_part(
        &mut archive,
        "ppt/notesMasters/notesMaster1.xml",
        &format!(
            "{QICUT_XML_HEAD}<p:notesMaster {QICUT_OOXML_NS}><p:cSld><p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg><p:spTree>{QICUT_GROUP_SHAPES}{note_picture}{note_body}</p:spTree></p:cSld>{QICUT_COLOR_MAP}</p:notesMaster>"
        ),
        stored,
    )?;
    qicut_write_xml_part(
        &mut archive,
        "ppt/notesMasters/_rels/notesMaster1.xml.rels",
        &qicut_relationships(&[("rId1", "theme", "../theme/theme2.xml")]),
        stored,
    )?;

    for (index, (image_path, moment_us)) in pages.iter().enumerate() {
        let number = index + 1;
        let label = qicut_format_moment(*moment_us);
        qicut_write_xml_part(
            &mut archive,
            &format!("ppt/slides/slide{number}.xml"),
            &format!(
                "{QICUT_XML_HEAD}<p:sld {QICUT_OOXML_NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{QICUT_GROUP_SHAPES}<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Picture 1\" descr=\"{}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId2\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{slide_width}\" cy=\"{slide_height}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>",
                qicut_xml_escape(&label)
            ),
            stored,
        )?;
        qicut_write_xml_part(
            &mut archive,
            &format!("ppt/slides/_rels/slide{number}.xml.rels"),
            &qicut_relationships(&[
                ("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
                ("rId2", "image", &format!("../media/image{number}.jpeg")),
                (
                    "rId3",
                    "notesSlide",
                    &format!("../notesSlides/notesSlide{number}.xml"),
                ),
            ]),
            stored,
        )?;
        qicut_write_file_part(
            &mut archive,
            &format!("ppt/media/image{number}.jpeg"),
            image_path,
            stored,
        )?;
        let notes_text = qicut_placeholder(
            3,
            "Notes Placeholder 2",
            "<p:ph type=\"body\" idx=\"1\"/>",
            None,
            Some(&label),
        );
        let slide_image = qicut_placeholder(
            2,
            "Slide Image Placeholder 1",
            "<p:ph type=\"sldImg\"/>",
            None,
            None,
        );
        qicut_write_xml_part(
            &mut archive,
            &format!("ppt/notesSlides/notesSlide{number}.xml"),
            &format!(
                "{QICUT_XML_HEAD}<p:notes {QICUT_OOXML_NS}><p:cSld><p:spTree>{QICUT_GROUP_SHAPES}{slide_image}{notes_text}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"
            ),
            stored,
        )?;
        qicut_write_xml_part(
            &mut archive,
            &format!("ppt/notesSlides/_rels/notesSlide{number}.xml.rels"),
            &qicut_relationships(&[
                ("rId1", "notesMaster", "../notesMasters/notesMaster1.xml"),
                ("rId2", "slide", &format!("../slides/slide{number}.xml")),
            ]),
            stored,
        )?;
    }

    archive
        .finish()
        .map_err(|error| QiCutRenderError::StillDocument(error.to_string()))?;
    Ok(())
}

fn qicut_write_xml_part(
    archive: &mut ZipWriter<File>,
    name: &str,
    xml: &str,
    options: SimpleFileOptions,
) -> Result<(), QiCutRenderError> {
    archive
        .start_file(name, options)
        .map_err(|error| QiCutRenderError::StillDocument(error.to_string()))?;
    archive.write_all(xml.as_bytes())?;
    Ok(())
}

fn qicut_write_file_part(
    archive: &mut ZipWriter<File>,
    name: &str,
    path: &Path,
    options: SimpleFileOptions,
) -> Result<(), QiCutRenderError> {
    archive
        .start_file(name, options)
        .map_err(|error| QiCutRenderError::StillDocument(error.to_string()))?;
    let mut source = File::open(path)?;
    copy(&mut source, archive)?;
    Ok(())
}

fn qicut_relationships(entries: &[(&str, &str, &str)]) -> String {
    let entries = entries
        .iter()
        .map(|(id, kind, target)| {
            let kind = if kind.starts_with("http") {
                (*kind).to_owned()
            } else {
                format!("{QICUT_REL_NS}/{kind}")
            };
            format!(
                "<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"/>",
                qicut_xml_escape(id),
                qicut_xml_escape(&kind),
                qicut_xml_escape(target)
            )
        })
        .collect::<String>();
    format!(
        "{QICUT_XML_HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{entries}</Relationships>"
    )
}

fn qicut_relationships_owned(entries: &[(String, String, String)]) -> String {
    let entries: Vec<(&str, &str, &str)> = entries
        .iter()
        .map(|(id, kind, target)| (id.as_str(), kind.as_str(), target.as_str()))
        .collect();
    qicut_relationships(&entries)
}

fn qicut_theme_xml(name: &str) -> String {
    let colors = [
        ("dk1", "000000"),
        ("lt1", "FFFFFF"),
        ("dk2", "1F2937"),
        ("lt2", "F3F4F6"),
        ("accent1", "2F9E63"),
        ("accent2", "3CBC93"),
        ("accent3", "55BFD0"),
        ("accent4", "1A93FE"),
        ("accent5", "D97706"),
        ("accent6", "DC2626"),
        ("hlink", "1A93FE"),
        ("folHlink", "7A7A7A"),
    ]
    .iter()
    .map(|(key, value)| format!("<a:{key}><a:srgbClr val=\"{value}\"/></a:{key}>"))
    .collect::<String>();
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line = |width| {
        format!(
            "<a:ln w=\"{width}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\">{fill}<a:prstDash val=\"solid\"/><a:miter lim=\"800000\"/></a:ln>"
        )
    };
    let font = |face: &str| {
        format!("<a:latin typeface=\"{face}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>")
    };
    format!(
        "{QICUT_XML_HEAD}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"{}\"><a:themeElements><a:clrScheme name=\"QiCut\">{colors}</a:clrScheme><a:fontScheme name=\"QiCut\"><a:majorFont>{}</a:majorFont><a:minorFont>{}</a:minorFont></a:fontScheme><a:fmtScheme name=\"QiCut\"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        qicut_xml_escape(name),
        font("Helvetica Neue"),
        font("Helvetica Neue"),
        line(6_350),
        line(12_700),
        line(19_050)
    )
}

fn qicut_placeholder(
    id: u8,
    name: &str,
    placeholder: &str,
    geometry: Option<(u64, u64, u64, u64)>,
    text: Option<&str>,
) -> String {
    let locks = if placeholder.contains("sldImg") {
        "<a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/>"
    } else {
        "<a:spLocks noGrp=\"1\"/>"
    };
    let xfrm = geometry
        .map(|(x, y, cx, cy)| format!("<a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>"))
        .unwrap_or_default();
    let body = text
        .map(|text| {
            let paragraph = if text.is_empty() {
                "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>".to_owned()
            } else {
                format!(
                    "<a:p><a:r><a:rPr lang=\"en-US\" dirty=\"0\"/><a:t>{}</a:t></a:r></a:p>",
                    qicut_xml_escape(text)
                )
            };
            format!("<p:txBody><a:bodyPr/><a:lstStyle/>{paragraph}</p:txBody>")
        })
        .unwrap_or_default();
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{}\"/><p:cNvSpPr>{locks}</p:cNvSpPr><p:nvPr>{placeholder}</p:nvPr></p:nvSpPr><p:spPr>{xfrm}</p:spPr>{body}</p:sp>",
        qicut_xml_escape(name)
    )
}

fn qicut_xml_escape(value: &str) -> String {
    value
        .chars()
        .filter(|character| {
            matches!(*character, '\u{9}' | '\u{a}' | '\u{d}')
                || (*character >= '\u{20}' && *character <= '\u{d7ff}')
                || (*character >= '\u{e000}' && *character <= '\u{fffd}')
                || (*character >= '\u{10000}' && *character <= '\u{10ffff}')
        })
        .map(|character| match character {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            '"' => "&quot;".to_owned(),
            '\'' => "&apos;".to_owned(),
            _ => character.to_string(),
        })
        .collect()
}

fn qicut_pdf_utf16_hex(value: &str) -> String {
    let mut encoded = String::from("<FEFF");
    for unit in value.encode_utf16() {
        use std::fmt::Write as _;
        let _ = write!(encoded, "{unit:04X}");
    }
    encoded.push('>');
    encoded
}

fn qicut_format_moment(moment_us: u64) -> String {
    let millis = moment_us / 1_000;
    let total_seconds = millis / 1_000;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        total_seconds / 3_600,
        (total_seconds / 60) % 60,
        total_seconds % 60,
        millis % 1_000
    )
}

fn qicut_clamp_emu(value: f64) -> u64 {
    value
        .round()
        .clamp(QICUT_PPTX_MIN_EDGE_EMU, QICUT_PPTX_MAX_EDGE_EMU) as u64
}

fn qicut_utc_timestamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (seconds / 86_400) as i64;
    let day_seconds = seconds % 86_400;
    let (year, month, day) = qicut_civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        day_seconds / 3_600,
        (day_seconds / 60) % 60,
        day_seconds % 60
    )
}

fn qicut_civil_from_days(days_since_epoch: i64) -> (i64, i64, i64) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    (year, month, day)
}
