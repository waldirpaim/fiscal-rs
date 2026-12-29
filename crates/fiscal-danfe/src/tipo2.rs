//! DANFE Simplificado Tipo 2, authorised NF-e in normal issuance (NT 2026.003).

mod fixed;

use fiscal_pdf::{Fpdf, Orientation, PageFormat, PageSize, QrEcc, Rotation, Unit};

use crate::conversions::forma_pagamento;
use crate::error::DanfeError;
use crate::format::{cep_number, chave_acesso, cnpj_ou_cpf};
use crate::model::{Address, Nfe, TpAmb, TpEmis, TpImp};

const WIDTH: f64 = 100.0;
const MARGIN: f64 = 4.0;
const STEP: f64 = 4.0;
const FONT: &str = "Helvetica";
const TITLE: &str = "DANFE Simplificado Tipo 2";

/// Renders a previously authorised model 55 with `tpImp=6` using the QR URL in its XML.
pub fn render_tipo2(nfe: &Nfe, compress: bool) -> Result<Vec<u8>, DanfeError> {
    render(nfe, compress, false)
}

/// Renders the authorised Tipo 2 on fixed 100 × 150 mm sheets with a side QR Code.
pub fn render_tipo2_100x150(nfe: &Nfe, compress: bool) -> Result<Vec<u8>, DanfeError> {
    render(nfe, compress, true)
}

fn render(nfe: &Nfe, compress: bool, fixed_sheet: bool) -> Result<Vec<u8>, DanfeError> {
    let invalid = |message: &str| DanfeError::InvalidNfe(message.into());
    if nfe.ide.modelo != 55 || nfe.ide.tp_imp != TpImp::SimplificadoTipo2 {
        return Err(invalid("o Tipo 2 exige NF-e modelo 55 com tpImp=6"));
    }
    if nfe.ide.tp_emis != TpEmis::Normal {
        return Err(invalid("neste leiaute o Tipo 2 exige emissão normal"));
    }
    let key = nfe.chave();
    let authorization = &nfe.proc_nfe;
    if key.len() != 44
        || !key
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
        || authorization.ch_nfe != key
        || authorization.tp_amb != nfe.ide.tp_amb
        || !matches!(authorization.c_stat, 100 | 120 | 150)
        || authorization.n_prot.trim().is_empty()
    {
        return Err(invalid(
            "a impressão exige protocolo de autorização correspondente",
        ));
    }
    let emitted = nfe
        .ide
        .d_emi
        .ok_or_else(|| invalid("data de emissão ausente"))?;
    let received = authorization
        .dh_recbto
        .ok_or_else(|| invalid("data do protocolo ausente"))?;
    let supplement = &nfe.inf_nfe_supl;
    let env = if nfe.ide.tp_amb == TpAmb::Homologacao {
        "2"
    } else {
        "1"
    };
    let qr = supplement.qr_code.trim();
    let params = qr.split_once("?p=").map(|(_, value)| value);
    if !is_web_url(qr)
        || !is_web_url(&supplement.url_chave)
        || !params.is_some_and(|p| match p.split('|').collect::<Vec<_>>().as_slice() {
            [ch, "3", amb] | [ch, "2", amb, _, _] => *ch == key && *amb == env,
            _ => false,
        })
    {
        return Err(invalid(
            "QR Code ou endereço de consulta ausente ou incompatível com a NF-e",
        ));
    }

    let mut pdf = Fpdf::new(Orientation::Portrait, Unit::Mm, PageFormat::A4);
    pdf.set_title(TITLE);
    pdf.set_compression(compress);

    let header = wrap(
        &mut pdf,
        vec![
            (true, nfe.emit.x_nome.clone()),
            (false, document_id(&nfe.emit.cnpj_cpf)),
            (false, address(&nfe.emit.ender_emit)),
        ],
    );
    let totals = &nfe.total.icms_tot;
    let reform = &nfe.total.ibs_cbs_tot;
    let mut amounts = vec![
        ("Total de itens", nfe.det.len().to_string(), false),
        ("Valor total dos itens (R$)", totals.v_prod.money(), false),
    ];
    for (label, value) in [
        ("Frete", totals.v_frete),
        ("Seguro", totals.v_seg),
        ("Outras despesas", totals.v_outro),
        ("Desconto", totals.v_desc),
        ("CBS", reform.v_cbs),
        ("IBS", reform.v_ibs),
        ("IS", reform.v_is),
    ] {
        if !value.is_zero() {
            amounts.push((label, value.money(), false));
        }
    }
    amounts.push(("VALOR A PAGAR (R$)", totals.v_nf.money(), true));
    pdf.set_font(FONT, "", 8.0);
    let mut payments = Vec::new();
    for payment in &nfe.pag {
        let value = payment.v_pag.money();
        let mut label = forma_pagamento(&payment.t_pag, &payment.x_pag);
        pdf.word_wrap(
            &mut label,
            WIDTH - 2.0 * MARGIN - pdf.get_string_width(&value) - 3.0,
            0.0,
        );
        let mut lines = label.lines();
        payments.push((lines.next().unwrap_or_default().to_owned(), value));
        payments.extend(lines.map(|line| (line.to_owned(), String::new())));
    }

    let consultation = wrap(
        &mut pdf,
        vec![
            (true, "Consulte pela Chave de Acesso em".into()),
            (false, supplement.url_chave.clone()),
            (true, chave_acesso(&key)),
        ],
    );
    let mut consumer = vec![(true, "CONSUMIDOR".into())];
    if nfe.dest.cnpj_cpf.is_empty() && nfe.dest.id_estrangeiro.is_empty() {
        consumer.push((false, "Consumidor não identificado".into()));
    } else {
        consumer.extend([
            (false, nfe.dest.x_nome.clone()),
            (false, document_id(&nfe.dest.cnpj_cpf)),
            (false, nfe.dest.id_estrangeiro.clone()),
            (false, address(&nfe.dest.ender_dest)),
        ]);
    }
    let identity = vec![
        (
            true,
            format!("NF-e {:09}    SÉRIE {:03}", nfe.ide.n_nf, nfe.ide.serie),
        ),
        (false, format!("Emissão {}", emitted.datetime_br())),
        (
            false,
            format!("Protocolo de autorização: {}", authorization.n_prot),
        ),
        (
            false,
            format!("Data de autorização {}", received.datetime_br()),
        ),
    ];

    let mut footer = Vec::new();
    if nfe.ide.tp_amb == TpAmb::Homologacao {
        footer.push((
            true,
            "EMITIDA EM AMBIENTE DE HOMOLOGAÇÃO - SEM VALOR FISCAL".into(),
        ));
    }
    if authorization.c_stat == 120 && !authorization.x_motivo.trim().is_empty() {
        footer.push((false, authorization.x_motivo.clone()));
    }
    footer.push((false, nfe.inf_adic.inf_ad_fisco.clone()));
    footer.push((false, nfe.inf_adic.inf_cpl.clone()));
    if fixed_sheet {
        return fixed::render(
            pdf,
            nfe,
            fixed::Sections {
                header,
                amounts,
                payments,
                consultation,
                consumer,
                identity,
                footer,
                qr,
            },
        );
    }
    let consumer = wrap(&mut pdf, consumer);
    let identity = wrap(&mut pdf, identity);
    let footer = wrap(&mut pdf, footer);

    let products = product_rows(&mut pdf, nfe);
    let table_height = 6.0 + products.iter().map(product_row_height).sum::<f64>();
    let text_lines = header.len()
        + amounts.len()
        + payments.len()
        + 1
        + consultation.len()
        + consumer.len()
        + identity.len()
        + footer.len();
    // Fixed space for the title, headings, rules, QR Code and margins.
    let height = 90.0 + table_height + STEP * text_lines as f64;
    if height > 5080.0 {
        return Err(invalid(
            "o conteúdo excede o comprimento de uma página de bobina",
        ));
    }
    pdf.add_page_with(
        Orientation::Portrait,
        PageSize {
            w: WIDTH,
            h: height,
        },
        Rotation::default(),
    );

    pdf.set_line_width(0.18);
    pdf.set_font(FONT, "B", 12.0);
    pdf.text((WIDTH - pdf.get_string_width(TITLE)) / 2.0, 8.0, TITLE);
    let mut y = draw(&mut pdf, &header, 13.0, true);
    pdf.set_font(FONT, "B", 9.0);
    pdf.text(MARGIN, y + 1.0, "PRODUTOS / SERVIÇOS");
    y += 3.0;
    draw_products(&mut pdf, &products, y);
    y += table_height + 5.0;

    for (label, value, bold) in &amounts {
        value_line(&mut pdf, y, label, value, *bold);
        y += STEP;
    }
    rule(&mut pdf, y - 1.5);
    value_line(
        &mut pdf,
        y + 2.0,
        "FORMA DE PAGAMENTO",
        "VALOR PAGO (R$)",
        true,
    );
    y += 7.0;
    for (label, value) in &payments {
        value_line(&mut pdf, y, label, value, false);
        y += STEP;
    }
    value_line(&mut pdf, y, "Troco", &nfe.pag_v_troco.money(), false);
    y += STEP + 1.5;

    for (section, centered) in [
        (&consultation, true),
        (&consumer, false),
        (&identity, false),
    ] {
        rule(&mut pdf, y - 3.0);
        y = draw(&mut pdf, section, y + 1.5, centered);
    }
    // Reserve a 40 mm square with at least 4 mm of clear space around the QR image.
    pdf.qr_code_sized((WIDTH - 36.0) / 2.0, y + 4.0, 36.0, qr, QrEcc::Medium);
    rule(&mut pdf, y + 43.0);
    draw(&mut pdf, &footer, y + 48.0, true);
    Ok(pdf.output()?)
}

const PRODUCT_WIDTHS: [f64; 6] = [10.0, 33.0, 14.0, 7.0, 14.0, 14.0];
type ProductRow = [String; 6];

fn product_rows(pdf: &mut Fpdf, nfe: &Nfe) -> Vec<ProductRow> {
    nfe.det
        .iter()
        .map(|item| {
            let prod = &item.prod;
            let quantity = prod.q_com.format_br(4, true);
            let price = prod.v_un_com.format_br(10, true);
            let cents = price.find(',').expect("fractional price") + 3;
            let last = price.trim_end_matches('0').len().max(cents);
            let mut row = [
                prod.c_prod.clone(),
                prod.x_prod.clone(),
                quantity
                    .trim_end_matches('0')
                    .trim_end_matches(',')
                    .to_owned(),
                prod.u_com.clone(),
                price[..last].to_owned(),
                prod.v_prod.money(),
            ];
            if !item.inf_ad_prod.is_empty() {
                row[1].push('\n');
                row[1].push_str(&item.inf_ad_prod);
            }
            for (column, (value, width)) in row.iter_mut().zip(PRODUCT_WIDTHS).enumerate() {
                pdf.set_font(FONT, if column == 2 { "B" } else { "" }, 8.0);
                pdf.word_wrap(value, width - 2.0, 0.0);
            }
            row
        })
        .collect()
}

fn product_row_height(row: &ProductRow) -> f64 {
    let lines = row
        .iter()
        .map(|value| value.lines().count())
        .max()
        .unwrap_or(1);
    STEP * lines.max(1) as f64 + 2.0
}

fn draw_products(pdf: &mut Fpdf, products: &[ProductRow], top: f64) {
    rule(pdf, top);
    let mut left = MARGIN;
    pdf.set_font(FONT, "B", 7.0);
    for (label, width) in ["CÓD.", "DESCRIÇÃO", "QTDE.", "UN", "V. UNIT.", "V. TOTAL"]
        .into_iter()
        .zip(PRODUCT_WIDTHS)
    {
        pdf.text(
            left + (width - pdf.get_string_width(label)) / 2.0,
            top + 4.0,
            label,
        );
        left += width;
    }
    let mut y = top + 6.0;
    rule(pdf, y);
    for row in products {
        let mut left = MARGIN;
        for (column, (value, width)) in row.iter().zip(PRODUCT_WIDTHS).enumerate() {
            pdf.set_font(FONT, if column == 2 { "B" } else { "" }, 8.0);
            for (index, line) in value.lines().enumerate() {
                let text_width = pdf.get_string_width(line);
                let x = match column {
                    2 | 4 | 5 => left + width - 1.0 - text_width,
                    3 => left + (width - text_width) / 2.0,
                    _ => left + 1.0,
                };
                pdf.text(x, y + 4.0 + STEP * index as f64, line);
            }
            left += width;
        }
        y += product_row_height(row);
        rule(pdf, y);
    }
    let mut x = MARGIN;
    pdf.line(x, top, x, y);
    for width in PRODUCT_WIDTHS {
        x += width;
        pdf.line(x, top, x, y);
    }
}

fn rule(pdf: &mut Fpdf, y: f64) {
    pdf.line(MARGIN, y, WIDTH - MARGIN, y);
}

fn value_line(pdf: &mut Fpdf, y: f64, label: &str, value: &str, bold: bool) {
    pdf.set_font(FONT, if bold { "B" } else { "" }, 8.0);
    pdf.text(MARGIN, y, label);
    pdf.text(WIDTH - MARGIN - pdf.get_string_width(value), y, value);
}

fn is_web_url(value: &str) -> bool {
    (value.starts_with("https://") || value.starts_with("http://"))
        && !value.chars().any(char::is_whitespace)
}

fn document_id(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    let label = if value.len() == 11 { "CPF" } else { "CNPJ" };
    format!("{label} {}", cnpj_ou_cpf(value))
}

fn address(value: &Address) -> String {
    let mut fields: Vec<_> = [
        &value.x_lgr,
        &value.nro,
        &value.x_cpl,
        &value.x_bairro,
        &value.x_mun,
        &value.uf,
    ]
    .into_iter()
    .filter(|text| !text.is_empty())
    .map(String::as_str)
    .collect();
    let cep = cep_number(value.cep);
    if value.cep != 0 {
        fields.push(&cep);
    }
    fields.join(", ")
}

fn wrap(pdf: &mut Fpdf, lines: Vec<(bool, String)>) -> Vec<(bool, String)> {
    let mut result = Vec::new();
    for (bold, mut text) in lines {
        pdf.set_font(FONT, if bold { "B" } else { "" }, 8.0);
        pdf.word_wrap(&mut text, WIDTH - 2.0 * MARGIN, 0.0);
        result.extend(text.lines().map(|line| (bold, line.to_owned())));
    }
    result
}

fn draw(pdf: &mut Fpdf, lines: &[(bool, String)], mut y: f64, centered: bool) -> f64 {
    for (bold, text) in lines {
        pdf.set_font(FONT, if *bold { "B" } else { "" }, 8.0);
        let x = if centered {
            (WIDTH - pdf.get_string_width(text)) / 2.0
        } else {
            MARGIN
        };
        pdf.text(x, y, text);
        y += STEP;
    }
    y
}
