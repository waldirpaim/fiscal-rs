//! DANFE Simplificado – Etiqueta on a 100 mm roll (MOC, section 2.12).

use fiscal_pdf::{Fpdf, Orientation, PageFormat, PageSize, Rotation, Unit};

use crate::error::DanfeError;
use crate::format::{chave_acesso, cnpj_ou_cpf, numero_documento_fiscal};
use crate::model::{Nfe, TpAmb, TpEmis, TpNf};

const WIDTH: f64 = 100.0;
const MARGIN: f64 = 4.0;
const LINE: f64 = 4.0;
const FONT: &str = "Helvetica";
const TITLE: &str = "DANFE Simplificado – Etiqueta";

/// Renders an authorised model 55 on a 100 mm roll, using the protocol in the XML.
/// This layout supports numeric access keys and normal or SVC issuance.
pub fn render_etiqueta(nfe: &Nfe, compress: bool) -> Result<Vec<u8>, DanfeError> {
    if nfe.ide.modelo != 55 {
        return Err(DanfeError::InvalidNfe(
            "a etiqueta exige NF-e modelo 55".into(),
        ));
    }
    if !matches!(
        nfe.ide.tp_emis,
        TpEmis::Normal | TpEmis::SvcAn | TpEmis::SvcRs
    ) {
        return Err(DanfeError::InvalidNfe(
            "a etiqueta suporta emissão normal ou SVC".into(),
        ));
    }
    let key = nfe.chave();
    if key.len() != 44 || !key.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(DanfeError::InvalidNfe(
            "a etiqueta de 100 mm exige chave de acesso numérica de 44 dígitos".into(),
        ));
    }
    let auth = &nfe.proc_nfe;
    if auth.n_prot.trim().is_empty()
        || auth.ch_nfe != key
        || auth.tp_amb != nfe.ide.tp_amb
        || !matches!(auth.c_stat, 100 | 120 | 150)
    {
        return Err(DanfeError::InvalidNfe(
            "a etiqueta exige protocolo de autorização correspondente à NF-e".into(),
        ));
    }
    let emission = nfe
        .ide
        .d_emi
        .ok_or_else(|| DanfeError::InvalidNfe("data de emissão ausente".into()))?;
    let protocol_time = auth
        .dh_recbto
        .ok_or_else(|| DanfeError::InvalidNfe("data do protocolo ausente".into()))?;
    let mut pdf = Fpdf::new(Orientation::Landscape, Unit::Mm, PageFormat::A4);
    pdf.set_title(TITLE);
    pdf.set_compression(compress);
    pdf.set_font(FONT, "", 9.0);

    let mut issuer = nfe.emit.x_nome.clone();
    let mut recipient = nfe.dest.x_nome.clone();
    pdf.word_wrap(&mut issuer, WIDTH - 2.0 * MARGIN, 0.0);
    pdf.word_wrap(&mut recipient, WIDTH - 2.0 * MARGIN, 0.0);
    let items: Vec<_> = nfe
        .det
        .iter()
        .map(|item| {
            let prod = &item.prod;
            let mut name = format!("{}  {}", prod.c_prod, prod.x_prod);
            let qty = prod.q_com.format_br(4, true);
            let qty = format!(
                "{} {}",
                qty.trim_end_matches('0').trim_end_matches(','),
                prod.u_com
            );
            pdf.set_font(FONT, "B", 9.0);
            let qty_x = WIDTH - MARGIN - pdf.get_string_width(&qty);
            pdf.set_font(FONT, "", 9.0);
            pdf.word_wrap(&mut name, qty_x - 2.0 * MARGIN, 0.0);

            let unit = prod.v_un_com.format_br(10, true);
            let cents_end = unit.find(',').expect("format with fractional digits") + 3;
            let unit_end = unit.trim_end_matches('0').len().max(cents_end);
            let values = format!(
                "UNIT. R$ {}    TOTAL DO ITEM R$ {}",
                &unit[..unit_end],
                prod.v_prod.money()
            );
            (name, qty, qty_x, values)
        })
        .collect();
    let items_height = if items.is_empty() {
        0.0
    } else {
        6.0 + items
            .iter()
            .map(|(name, ..)| LINE * (name.lines().count().max(1) + 1) as f64 + 2.0)
            .sum::<f64>()
    };
    let homologation = nfe.ide.tp_amb == TpAmb::Homologacao;
    let party_lines = (issuer.lines().count() + recipient.lines().count()) as f64;
    let height = 77.0 + LINE * party_lines + items_height + if homologation { LINE } else { 0.0 };
    // PDF 1.3 uses a maximum page length of 14,400 points.
    if height > 5080.0 {
        return Err(DanfeError::InvalidNfe(
            "os itens excedem o comprimento de uma página de etiqueta; use o DANFE A4".into(),
        ));
    }
    let orientation = if height < WIDTH {
        Orientation::Landscape
    } else {
        Orientation::Portrait
    };
    pdf.add_page_with(
        orientation,
        PageSize {
            w: height.min(WIDTH),
            h: height.max(WIDTH),
        },
        Rotation::default(),
    );

    pdf.set_font(FONT, "B", 11.0);
    pdf.text(MARGIN, 6.5, TITLE);
    // CODE-128C has 277 bar/space modules for a 44-digit key. The 80 mm
    // symbol leaves at least 4 mm of silence on either side (> 10 modules).
    pdf.code128(&key, WIDTH - MARGIN - 80.0, 9.0, 12.0, 80.0);
    pdf.set_font(FONT, "B", 9.0);
    let grouped = chave_acesso(&key);
    pdf.text(
        WIDTH - MARGIN - pdf.get_string_width(&grouped),
        25.5,
        &grouped,
    );
    pdf.set_font(FONT, "B", 8.0);
    pdf.text(MARGIN, 30.5, "PROTOCOLO DE AUTORIZAÇÃO DE USO");
    pdf.set_font(FONT, "", 8.0);
    let protocol = format!("{}  {}", auth.n_prot, protocol_time.datetime_br());
    pdf.text(MARGIN, 34.5, &protocol);
    pdf.line(MARGIN, 38.0, WIDTH - MARGIN, 38.0);

    let operation = match nfe.ide.tp_nf {
        TpNf::Entrada => "ENTRADA",
        TpNf::Saida => "SAÍDA",
    };
    pdf.set_font(FONT, "B", 9.0);
    pdf.text(
        MARGIN,
        43.0,
        &format!(
            "{operation}   NF-e {}   SÉRIE {:03}   EMISSÃO {}",
            numero_documento_fiscal(&nfe.ide.n_nf.to_string()),
            nfe.ide.serie,
            emission.date_br(),
        ),
    );

    let issuer_details = party_details(&nfe.emit.cnpj_cpf, &nfe.emit.ender_emit.uf, &nfe.emit.ie);
    let recipient_id = if nfe.dest.cnpj_cpf.is_empty() {
        &nfe.dest.id_estrangeiro
    } else {
        &nfe.dest.cnpj_cpf
    };
    let recipient_details = party_details(recipient_id, &nfe.dest.ender_dest.uf, &nfe.dest.ie);
    let y = party(&mut pdf, 49.0, "EMITENTE", &issuer, &issuer_details);
    let mut y = party(
        &mut pdf,
        y,
        "DESTINATÁRIO / REMETENTE",
        &recipient,
        &recipient_details,
    );
    if !items.is_empty() {
        pdf.line(MARGIN, y - 3.0, WIDTH - MARGIN, y - 3.0);
        pdf.set_font(FONT, "B", 8.0);
        pdf.text(MARGIN, y + 1.0, "PRODUTOS");
        let column = "QUANTIDADE";
        pdf.text(
            WIDTH - MARGIN - pdf.get_string_width(column),
            y + 1.0,
            column,
        );
        y += 6.0;
        for (name, qty, qty_x, values) in items {
            pdf.set_font(FONT, "B", 9.0);
            pdf.text(qty_x, y, &qty);
            pdf.set_font(FONT, "", 9.0);
            for (index, line) in name.lines().enumerate() {
                pdf.text(MARGIN, y + LINE * index as f64, line);
            }
            y += LINE * name.lines().count().max(1) as f64;
            pdf.set_font(FONT, "", 8.0);
            pdf.text(MARGIN, y, &values);
            y += LINE + 2.0;
        }
    }
    pdf.line(MARGIN, y - 3.0, WIDTH - MARGIN, y - 3.0);
    pdf.set_font(FONT, "B", 10.0);
    pdf.text(
        MARGIN,
        y + 2.0,
        &format!(
            "VALOR TOTAL DA NF-e   R$ {}",
            nfe.total.icms_tot.v_nf.money()
        ),
    );
    if homologation {
        pdf.set_font(FONT, "B", 8.0);
        pdf.text(
            MARGIN,
            y + 7.0,
            "AMBIENTE DE HOMOLOGAÇÃO – SEM VALOR FISCAL",
        );
    }
    Ok(pdf.output()?)
}

fn party_details(id: &str, uf: &str, ie: &str) -> String {
    let ie = if ie.trim().is_empty() { "—" } else { ie };
    format!("CNPJ/CPF: {}   UF: {uf}   IE: {ie}", cnpj_ou_cpf(id))
}

fn party(pdf: &mut Fpdf, mut y: f64, title: &str, name: &str, details: &str) -> f64 {
    pdf.set_font(FONT, "B", 8.0);
    pdf.text(MARGIN, y, title);
    pdf.set_font(FONT, "", 9.0);
    for line in name.lines() {
        y += LINE;
        pdf.text(MARGIN, y, line);
    }
    pdf.set_font(FONT, "", 8.0);
    pdf.text(MARGIN, y + LINE, details);
    y + 10.0
}
