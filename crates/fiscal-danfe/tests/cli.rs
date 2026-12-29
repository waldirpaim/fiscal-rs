//! Tests of the `fiscal-danfe` command line (the executable that keeps the LGPL crate out of
//! the caller's binary).

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const NFE: &str = include_str!("fixtures/nfe_55.xml");
const NFCE: &str = include_str!("fixtures/nfce_65.xml");
const CCE: &str = include_str!("fixtures/evento_cce.xml");

fn exe() -> Command {
    Command::new(env!("CARGO_BIN_EXE_fiscal-danfe"))
}

/// Runs the executable with `xml` on the standard input.
fn run(args: &[&str], xml: &[u8]) -> Output {
    let mut child = exe()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    // The child may exit before reading everything (rejected oversize input).
    let _ = child.stdin.take().expect("stdin").write_all(xml);
    child.wait_with_output().expect("output")
}

/// The PDF as text, one char per byte.
fn text(pdf: &[u8]) -> String {
    pdf.iter().map(|b| char::from(*b)).collect()
}

fn temp_file(name: &str, content: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fiscal-danfe-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join(name);
    std::fs::write(&path, content).expect("write");
    path
}

/// Removes the `protNFe` block.
fn without_protocol(xml: &str) -> String {
    let start = xml.find("<protNFe").expect("protNFe");
    let end = xml.find("</protNFe>").expect("end") + "</protNFe>".len();
    format!("{}{}", &xml[..start], &xml[end..])
}

#[test]
fn nfe_from_stdin_to_stdout() {
    let out = run(&[], NFE.as_bytes());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.starts_with(b"%PDF-"));
    assert!(text(&out.stdout).trim_end().ends_with("%%EOF"));
    assert!(out.stderr.is_empty());
}

#[test]
fn nfe_from_file_to_file() {
    let input = temp_file("nfe.xml", NFE.as_bytes());
    let output = input.with_file_name("nfe.pdf");
    let out = exe()
        .arg(&input)
        .arg("--saida")
        .arg(&output)
        .output()
        .expect("run");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty());
    assert!(std::fs::read(&output).expect("pdf").starts_with(b"%PDF-"));
}

#[test]
fn nfce_uses_the_receipt_width() {
    let out = run(&["--largura-bobina", "58"], NFCE.as_bytes());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pdf = text(&out.stdout);
    // 58 mm = 164.41 pt.
    assert!(
        pdf.contains("/MediaBox [0 0 164.4"),
        "{}",
        &pdf[..400.min(pdf.len())]
    );
}

#[test]
fn system_text_goes_to_the_footer() {
    let out = run(
        &["--sem-compressao", "--sistema", "NEXO-RS-TESTE"],
        NFE.as_bytes(),
    );
    assert!(out.status.success());
    assert!(text(&out.stdout).contains("NEXO-RS-TESTE"));
}

#[test]
fn protocol_is_completed_only_when_the_xml_has_none() {
    let bare = without_protocol(NFE);
    let args = [
        "--sem-compressao",
        "--protocolo-numero",
        "999888777666555",
        "--protocolo-data",
        "2026-07-20T10:40:00",
    ];

    let out = run(&["--sem-compressao"], bare.as_bytes());
    assert!(out.status.success());
    assert!(!text(&out.stdout).contains("999888777666555"));

    let out = run(&args, bare.as_bytes());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pdf = text(&out.stdout);
    assert!(pdf.contains("999888777666555"));
    assert!(pdf.contains("20/07/2026"));

    // With a protocol in the XML, the one from the command line is ignored.
    let out = run(&args, NFE.as_bytes());
    assert!(out.status.success());
    let pdf = text(&out.stdout);
    assert!(pdf.contains("135260000012345"));
    assert!(!pdf.contains("999888777666555"));
}

#[test]
fn offline_nfce_with_protocol_drops_the_contingency_notice() {
    let offline = without_protocol(NFCE).replace("<tpEmis>1</tpEmis>", "<tpEmis>9</tpEmis>");

    let out = run(&["--sem-compressao"], offline.as_bytes());
    assert!(out.status.success());
    let pdf = text(&out.stdout);
    assert!(
        pdf.contains("EMITIDA EM CONTING"),
        "contingency notice expected"
    );

    let out = run(
        &["--sem-compressao", "--protocolo-numero", "151260000099999"],
        offline.as_bytes(),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pdf = text(&out.stdout);
    assert!(pdf.contains("151260000099999"));
    assert!(!pdf.contains("EMITIDA EM CONTING"));
}

#[test]
fn invalid_xml_exits_with_4_and_does_not_echo_the_input() {
    let out = run(&[], b"<nfe>segredo-no-xml");
    assert_eq!(out.status.code(), Some(4));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.starts_with("fiscal-danfe: "));
    assert!(!stderr.contains("segredo-no-xml"));
}

#[test]
fn usage_errors_exit_with_2() {
    for args in [
        &["--nao-existe"][..],
        &["--margem"],
        &["--margem", "abc"],
        &["--largura-bobina", "10"],
        &["a.xml", "b.xml"],
        &["--protocolo-status"],
    ] {
        let out = run(args, b"");
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn bad_protocol_values_exit_with_2() {
    let bare = without_protocol(NFE);
    for args in [
        &["--protocolo-numero", "1", "--protocolo-status", "x"][..],
        &["--protocolo-numero", "1", "--protocolo-data", "ontem"],
    ] {
        let out = run(args, bare.as_bytes());
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn missing_files_exit_with_3() {
    let out = exe().arg("/nao/existe/nota.xml").output().expect("run");
    assert_eq!(out.status.code(), Some(3));
    let out = run(&["--logo", "/nao/existe/logo.png"], NFE.as_bytes());
    assert_eq!(out.status.code(), Some(3));
}

#[test]
fn oversize_input_is_rejected() {
    let big = vec![b' '; 10 * 1024 * 1024 + 1];
    let out = run(&[], &big);
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stderr).contains("10 MiB"));
}

#[test]
fn help_prints_the_usage() {
    let out = exe().arg("--help").output().expect("run");
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.starts_with("Uso: fiscal-danfe"));
    assert!(help.contains("--protocolo-numero"));
    assert!(help.contains("--sem-compressao"));
}

#[test]
fn event_danfe_from_the_event_file() {
    let evento = temp_file("cce.xml", CCE.as_bytes());
    let evento = evento.to_str().expect("path");
    let out = run(&["--sem-compressao", "--evento", evento], NFE.as_bytes());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pdf = text(&out.stdout);
    assert!(pdf.starts_with("%PDF-"));
    assert!(pdf.contains("Carta de Correcao"));
    assert!(pdf.contains("135260000098765"));
}

#[test]
fn event_errors_use_their_own_codes() {
    let evento = temp_file("cce-ok.xml", CCE.as_bytes());
    let evento = evento.to_str().expect("path");
    let out = run(
        &["--evento", evento, "--protocolo-numero", "1"],
        NFE.as_bytes(),
    );
    assert_eq!(out.status.code(), Some(2));

    let out = run(&["--evento", "/nao/existe/evento.xml"], NFE.as_bytes());
    assert_eq!(out.status.code(), Some(3));

    let invalid = temp_file(
        "evento-ruim.xml",
        b"<procEventoNFe><evento/></procEventoNFe>",
    );
    let out = run(
        &["--evento", invalid.to_str().expect("path")],
        NFE.as_bytes(),
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("fiscal-danfe: evento: "));
}

#[test]
fn etiqueta_uses_100_mm_and_marks_homologation() {
    let xml = NFE
        .replace("<tpAmb>1</tpAmb>", "<tpAmb>2</tpAmb>")
        .replace("<qCom>3.0000</qCom>", "<qCom>3.1250</qCom>");
    let out = run(&["--etiqueta", "--sem-compressao"], xml.as_bytes());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pdf = text(&out.stdout);
    assert!(pdf.contains("/Count 1"));
    // 100 mm = 283.46 pt.
    assert!(pdf.contains("/MediaBox [0 0 283.46"));
    assert!(pdf.contains("DANFE Simplificado"));
    assert!(pdf.contains("135260000012345"));
    assert!(pdf.contains("PRODUTOS"));
    assert!(pdf.contains("QUANTIDADE"));
    assert!(pdf.contains("10 CX"));
    assert!(pdf.contains("3,125 UN"));
    assert!(pdf.contains("1 UN"));
    assert!(pdf.contains("UNIT. R$ 45,50    TOTAL DO ITEM R$ 455,00"));
    assert!(pdf.contains("SEM VALOR FISCAL"));
}

#[test]
fn etiqueta_requires_a_model_55_with_its_own_authorisation() {
    let bare = without_protocol(NFE);
    let mismatch = NFE.replace("135260000012345", "");
    let alpha = NFE.replace(
        "35260711222333000181550010000012341123456780",
        "352607AB222333000181550010000012341123456780",
    );
    for xml in [bare.as_str(), &mismatch, &alpha, NFCE] {
        let out = run(&["--etiqueta"], xml.as_bytes());
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn tipo2_prints_an_authorised_model_55_with_xml_qr() {
    let key = "35260711222333000181550010000012341123456780";
    let supplemental = format!(
        "<infNFeSupl><qrCode>https://example.test/consulta?p={key}|3|1</qrCode><urlChave>https://example.test/consulta</urlChave></infNFeSupl>"
    );
    let xml = NFE
        .replace("<tpImp>1</tpImp>", "<tpImp>6</tpImp>")
        .replace("</NFe>", &format!("{supplemental}</NFe>"));
    let out = run(&["--tipo2", "--sem-compressao"], xml.as_bytes());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pdf = text(&out.stdout);
    assert!(pdf.contains("/MediaBox [0 0 283.46"));
    assert!(pdf.contains("DANFE Simplificado Tipo 2"));
    assert!(pdf.contains("135260000012345"));
    for cell in [
        "DESCRI",
        "QTDE.",
        "V. UNIT.",
        "V. TOTAL",
        "(10) Tj",
        "(CX) Tj",
        "(45,50) Tj",
        "Troco",
    ] {
        assert!(pdf.contains(cell), "campo ausente: {cell}");
    }
    let alert = xml.replace("<cStat>100</cStat>", "<cStat>120</cStat>");
    let alert = run(&["--tipo2", "--sem-compressao"], alert.as_bytes());
    assert!(alert.status.success());
    assert!(text(&alert.stdout).contains("Autorizado o uso da NF-e"));
    for invalid in [
        NFE.to_owned(),
        xml.replace("|3|1", "|3|2"),
        xml.replace(&supplemental, ""),
    ] {
        let rejected = run(&["--tipo2"], invalid.as_bytes());
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
    }
}

#[test]
fn tipo2_fixed_sheets_repeat_the_key_and_paginate_whole_items() {
    let key = "35260711222333000181550010000012341123456780";
    let supplemental = format!(
        "<infNFeSupl><qrCode>https://example.test/consulta?p={key}|3|1</qrCode><urlChave>https://example.test/consulta</urlChave></infNFeSupl>"
    );
    let xml = NFE
        .replace("<tpImp>1</tpImp>", "<tpImp>6</tpImp>")
        .replace("</NFe>", &format!("{supplemental}</NFe>"));
    let start = xml.find("<det nItem=\"1\">").unwrap();
    let end = xml.rfind("</det>").unwrap() + "</det>".len();
    let item_end = xml[start..].find("</det>").unwrap() + "</det>".len();
    let example = &xml[start..start + item_end];
    let items: String = (1..=18)
        .map(|index| {
            example
                .replace("nItem=\"1\"", &format!("nItem=\"{index}\""))
                .replace(
                    "<cProd>0001</cProd>",
                    &format!("<cProd>X{index:02}</cProd>"),
                )
        })
        .collect();
    let long = format!("{}{items}{}", &xml[..start], &xml[end..]);
    let normal = run(&["--tipo2-100x150", "--sem-compressao"], xml.as_bytes());
    assert!(
        normal.status.success(),
        "{}",
        String::from_utf8_lossy(&normal.stderr)
    );
    let compact = text(&normal.stdout);
    let dimensions: Vec<f64> = compact
        .split_once("/MediaBox [0 0 ")
        .unwrap()
        .1
        .split_once(']')
        .unwrap()
        .0
        .split_whitespace()
        .map(|part| part.parse().unwrap())
        .collect();
    assert!((dimensions[0] * 25.4 / 72.0 - 100.0).abs() < 0.01);
    assert!((dimensions[1] * 25.4 / 72.0 - 150.0).abs() < 0.01);
    assert!(compact.contains("/Count 1"));

    let continued = run(&["--tipo2-100x150", "--sem-compressao"], long.as_bytes());
    assert!(
        continued.status.success(),
        "{}",
        String::from_utf8_lossy(&continued.stderr)
    );
    let pdf = text(&continued.stdout);
    let pages: usize = pdf
        .split("/Count ")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(pages > 1);
    assert_eq!(
        pdf.matches("3526 0711 2223 3300 0181 5500 1000 0012 3411 2345 6780")
            .count(),
        pages
    );
    assert_eq!(pdf.matches("VALOR A PAGAR").count(), 1);
    for i in 1..=pages {
        assert!(pdf.contains(&format!("({i}/{pages}) Tj")));
    }
    for index in 1..=18 {
        assert_eq!(pdf.matches(&format!("(X{index:02}) Tj")).count(), 1);
    }
}
