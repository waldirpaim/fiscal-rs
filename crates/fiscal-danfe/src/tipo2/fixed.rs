//! Fixed sheets with the consultation QR Code beside the fiscal identification.

use super::{
    DanfeError, FONT, Fpdf, MARGIN, Nfe, Orientation, PageSize, QrEcc, Rotation, TITLE, WIDTH, rule,
};
use std::ops::Range;

const HEIGHT: f64 = 150.0;
const STEP: f64 = 2.8;
const QR_SIZE: f64 = 36.0;
const QR_BOX: f64 = 44.0;
const DETAILS_X: f64 = MARGIN + QR_BOX;
const TABLE_HEAD: f64 = 4.0;
const COLUMN_WIDTHS: [f64; 6] = [9.0, 32.0, 13.0, 7.0, 15.0, 16.0];

type TextLines = Vec<(bool, String)>;

pub(super) struct Sections<'a> {
    pub header: TextLines,
    pub amounts: Vec<(&'static str, String, bool)>,
    pub payments: Vec<(String, String)>,
    pub consultation: TextLines,
    pub consumer: TextLines,
    pub identity: TextLines,
    pub footer: TextLines,
    pub qr: &'a str,
}

struct Row {
    cells: [Vec<String>; 6],
    description_tail: Vec<String>,
}

impl Row {
    fn height(&self) -> f64 {
        let tallest = self.cells.iter().map(Vec::len).max().unwrap_or(1).max(1);
        1.0 + STEP * (tallest + self.description_tail.len()) as f64
    }
}

pub(super) fn render(
    mut pdf: Fpdf,
    nfe: &Nfe,
    mut sections: Sections<'_>,
) -> Result<Vec<u8>, DanfeError> {
    let rows: Vec<_> = nfe
        .det
        .iter()
        .map(|item| {
            let prod = &item.prod;
            let qty = prod.q_com.format_br(4, true);
            let price = prod.v_un_com.format_br(10, true);
            let cents = price.find(',').expect("fractional price") + 3;
            let price_end = price.trim_end_matches('0').len().max(cents);
            let mut description = prod.x_prod.clone();
            if !item.inf_ad_prod.is_empty() {
                description.push(' ');
                description.push_str(&item.inf_ad_prod);
            }
            let texts = [
                prod.c_prod.clone(),
                description,
                qty.trim_end_matches('0').trim_end_matches(',').to_owned(),
                prod.u_com.clone(),
                price[..price_end].to_owned(),
                prod.v_prod.money(),
            ];
            let mut cells = std::array::from_fn(|column| {
                pdf.set_font(FONT, if column == 2 { "B" } else { "" }, 7.0);
                let mut text = texts[column].clone();
                let w = COLUMN_WIDTHS[column] - 2.0;
                let (width, indent) = if column == 1 {
                    // The description can continue across the full row beneath the other fields.
                    let available = WIDTH - 2.0 * MARGIN - COLUMN_WIDTHS[0] - 2.0;
                    (available, available - w)
                } else {
                    (w, 0.0)
                };
                pdf.word_wrap(&mut text, width, indent);
                text.lines().map(str::to_owned).collect::<Vec<_>>()
            });
            let description_tail = if cells[1].len() > 1 {
                cells[1].split_off(1)
            } else {
                Vec::new()
            };
            Row {
                cells,
                description_tail,
            }
        })
        .collect();

    sections.consumer.extend(sections.identity);
    let details = wrap(&mut pdf, sections.consumer, WIDTH - DETAILS_X - MARGIN);
    let footer = wrap(&mut pdf, sections.footer, WIDTH - 2.0 * MARGIN);
    let details_height = QR_BOX.max(3.0 + STEP * details.len() as f64);
    let header_bottom = 13.0 + STEP * sections.header.len() as f64;
    let table_top = header_bottom + 2.0;
    let consultation_height = 2.0 + STEP * sections.consultation.len() as f64;
    let footer_height = 3.0 + STEP * footer.len() as f64;
    let summary_height = 5.0 + STEP * (sections.amounts.len() + sections.payments.len() + 2) as f64;
    let bottom_start = HEIGHT - MARGIN - consultation_height - details_height - footer_height;
    let row_space = bottom_start - table_top - TABLE_HEAD - 2.0;
    let pages = paginate(&rows, row_space, row_space - summary_height)?;

    let page_count = pages.len();
    for (index, range) in pages.into_iter().enumerate() {
        pdf.add_page_with(
            Orientation::Portrait,
            PageSize {
                w: WIDTH,
                h: HEIGHT,
            },
            Rotation::default(),
        );
        pdf.set_line_width(0.18);
        text(&mut pdf, TITLE, WIDTH / 2.0, 7.5, 11.0, true, Align::Center);
        if page_count > 1 {
            text(
                &mut pdf,
                &format!("{}/{page_count}", index + 1),
                WIDTH - MARGIN,
                7.5,
                7.0,
                true,
                Align::Right,
            );
        }
        draw(&mut pdf, &sections.header, WIDTH / 2.0, 12.0, Align::Center);
        text(
            &mut pdf,
            "PRODUTOS / SERVIÇOS",
            MARGIN,
            header_bottom,
            7.0,
            true,
            Align::Left,
        );
        let mut y = table(&mut pdf, &rows[range], table_top) + 2.0;
        if index + 1 == page_count {
            for (label, value, bold) in &sections.amounts {
                values(&mut pdf, label, value, y + 2.0, *bold);
                y += STEP;
            }
            rule(&mut pdf, y + 0.5);
            y += 2.0;
            values(
                &mut pdf,
                "FORMA DE PAGAMENTO",
                "VALOR PAGO (R$)",
                y + 2.0,
                true,
            );
            y += STEP;
            for (label, value) in &sections.payments {
                values(&mut pdf, label, value, y + 2.0, false);
                y += STEP;
            }
            values(&mut pdf, "Troco", &nfe.pag_v_troco.money(), y + 2.0, false);
        }
        let mut y = bottom_start;
        rule(&mut pdf, y);
        draw(
            &mut pdf,
            &sections.consultation,
            WIDTH / 2.0,
            y + 3.0,
            Align::Center,
        );
        y += consultation_height;
        // Align the first dark modules with the top of the consumer heading.
        pdf.qr_code_sized(MARGIN + 4.0, y + 1.5, QR_SIZE, sections.qr, QrEcc::Medium);
        draw(&mut pdf, &details, DETAILS_X, y + 4.0, Align::Left);
        y += details_height;
        rule(&mut pdf, y);
        draw(&mut pdf, &footer, WIDTH / 2.0, y + 3.0, Align::Center);
    }
    Ok(pdf.output()?)
}

/// Reserves room on the final sheet for the totals. Each item stays in a single row.
fn paginate(rows: &[Row], regular: f64, last: f64) -> Result<Vec<Range<usize>>, DanfeError> {
    if last < 0.0 || rows.iter().any(|row| row.height() > regular) {
        return Err(DanfeError::InvalidNfe(
            "um bloco não cabe na folha de 100 × 150 mm; use --tipo2 em bobina".into(),
        ));
    }

    let mut pages = Vec::new();
    let mut start = 0;
    let mut remaining: f64 = rows.iter().map(Row::height).sum();
    let reserve = usize::from(rows.last().is_some_and(|row| row.height() <= last));
    while start < rows.len() - reserve && remaining > last {
        let mut height = 0.0;
        let mut end = start;
        for row in &rows[start..rows.len() - reserve] {
            if height + row.height() > regular {
                break;
            }
            height += row.height();
            end += 1;
        }
        pages.push(start..end);
        start = end;
        remaining -= height;
    }
    pages.push(start..rows.len());
    Ok(pages)
}

fn table(pdf: &mut Fpdf, rows: &[Row], top: f64) -> f64 {
    rule(pdf, top);
    let mut x = MARGIN;
    for (label, width) in ["CÓD.", "DESCRIÇÃO", "QTDE.", "UN", "V. UNIT.", "V. TOTAL"]
        .into_iter()
        .zip(COLUMN_WIDTHS)
    {
        text(
            pdf,
            label,
            x + width / 2.0,
            top + 2.8,
            7.0,
            true,
            Align::Center,
        );
        x += width;
    }
    let mut y = top + TABLE_HEAD;
    rule(pdf, y);
    for row in rows {
        let mut left = MARGIN;
        let mut tallest = 1;
        for (col, (cell, width)) in row.cells.iter().zip(COLUMN_WIDTHS).enumerate() {
            let (x, align) = match col {
                2 | 4 | 5 => (left + width - 1.0, Align::Right),
                3 => (left + width / 2.0, Align::Center),
                _ => (left + 1.0, Align::Left),
            };
            for (index, value) in cell.iter().enumerate() {
                text(
                    pdf,
                    value,
                    x,
                    y + STEP * (index + 1) as f64,
                    7.0,
                    col == 2,
                    align,
                );
            }
            tallest = tallest.max(cell.len());
            left += width;
        }
        for (index, description) in row.description_tail.iter().enumerate() {
            text(
                pdf,
                description,
                MARGIN + COLUMN_WIDTHS[0] + 1.0,
                y + STEP * (tallest + index + 1) as f64,
                7.0,
                false,
                Align::Left,
            );
        }
        y += row.height();
        rule(pdf, y);
    }
    y
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

fn text(pdf: &mut Fpdf, value: &str, edge: f64, y: f64, size: f64, bold: bool, align: Align) {
    pdf.set_font(FONT, if bold { "B" } else { "" }, size);
    let width = pdf.get_string_width(value);
    let x = match align {
        Align::Left => edge,
        Align::Center => edge - width / 2.0,
        Align::Right => edge - width,
    };
    pdf.text(x, y, value);
}

fn wrap(pdf: &mut Fpdf, source: TextLines, width: f64) -> TextLines {
    let mut lines = Vec::new();
    for (bold, mut value) in source {
        pdf.set_font(FONT, if bold { "B" } else { "" }, 7.0);
        pdf.word_wrap(&mut value, width, 0.0);
        lines.extend(value.lines().map(|line| (bold, line.to_owned())));
    }
    lines
}

fn draw(pdf: &mut Fpdf, lines: &[(bool, String)], x: f64, y: f64, align: Align) {
    for (index, (bold, value)) in lines.iter().enumerate() {
        text(pdf, value, x, y + STEP * index as f64, 7.0, *bold, align);
    }
}

fn values(pdf: &mut Fpdf, label: &str, value: &str, y: f64, bold: bool) {
    text(pdf, label, MARGIN, y, 7.0, bold, Align::Left);
    text(pdf, value, WIDTH - MARGIN, y, 7.0, bold, Align::Right);
}
