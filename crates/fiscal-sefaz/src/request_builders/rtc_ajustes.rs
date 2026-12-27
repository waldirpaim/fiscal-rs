//! RTC events of stage 2 of NT 2026.011 (homologation 08/03/2027, production
//! 05/04/2027): payment links, incentivised areas, consortia and credit
//! reversals.
//!
//! Their XSDs were not published when these builders were written: tags and
//! order follow the layout tables of NT 2026.011 v1.01.

use fiscal_core::state_codes::get_state_code;
use fiscal_core::types::SefazEnvironment;
use fiscal_core::xml_utils::escape_xml;

use super::event_core::{build_event_id, event_types};
use super::helpers::build_event_xml_with_org;
use super::rtc::SVRS_ORG_CODE;

/// Arguments shared by the events of this module.
#[derive(Debug, Clone, Copy)]
pub struct RtcEventHeader<'a> {
    /// Access key of the referenced NF-e.
    pub access_key: &'a str,
    /// Event sequence number.
    pub seq: u32,
    /// SEFAZ environment.
    pub environment: SefazEnvironment,
    /// CNPJ or CPF of the author.
    pub tax_id: &'a str,
    /// State (UF) of the author, written in `<cOrgaoAutor>`.
    pub c_uf: &'a str,
    /// Version of the author's application.
    pub ver_aplic: &'a str,
}

/// Regular taxation of one item (`<gTribRegular>`, tpEvento=112124).
#[derive(Debug, Clone)]
pub struct RtcTribRegularItem {
    /// Item number.
    pub item: u32,
    /// CST of IBS/CBS (`CSTReg`).
    pub cst: String,
    /// Tax classification (`cClassTribReg`).
    pub c_class_trib: String,
    /// Effective rate of the state IBS, in percent.
    pub p_ibs_uf: f64,
    /// State IBS value.
    pub v_ibs_uf: f64,
    /// Effective rate of the city IBS, in percent.
    pub p_ibs_mun: f64,
    /// City IBS value.
    pub v_ibs_mun: f64,
    /// Effective CBS rate, in percent.
    pub p_cbs: f64,
    /// CBS value.
    pub v_cbs: f64,
}

/// Advance payment notes linked to one item (`<gPagAntecipado>`, 112160).
#[derive(Debug, Clone)]
pub struct RtcPagAntecipadoItem {
    /// Item number of the supply NF-e.
    pub item: u32,
    /// Access keys of the advance payment NF-e.
    pub ref_nfe: Vec<String>,
}

/// IBS and CBS values of one item (presumed and goods/services credits).
#[derive(Debug, Clone)]
pub struct RtcCreditoItem {
    /// Item number.
    pub item: u32,
    /// IBS value.
    pub v_ibs: f64,
    /// CBS value.
    pub v_cbs: f64,
}

/// Fuel credit reversal of one item (`<gConsumoComb>`, 211144).
#[derive(Debug, Clone)]
pub struct RtcEstornoCombItem {
    /// Item number.
    pub item: u32,
    /// IBS value.
    pub v_ibs: f64,
    /// CBS value.
    pub v_cbs: f64,
    /// Reversed quantity (`qComb`).
    pub quantidade: f64,
    /// Unit of `qComb`.
    pub unidade: String,
}

/// IBS due on one item entering an incentivised area (`<gTribIBS>`, 211170).
#[derive(Debug, Clone)]
pub struct RtcIbsEntradaItem {
    /// Item number.
    pub item: u32,
    /// IBS calculation base.
    pub v_bc: f64,
    /// CST of IBS.
    pub cst: String,
    /// Tax classification.
    pub c_class_trib: String,
    /// Effective rate of the state IBS, in percent, already at 70%.
    pub p_ibs_uf: f64,
    /// State IBS value.
    pub v_ibs_uf: f64,
    /// Effective rate of the city IBS, in percent, already at 70%.
    pub p_ibs_mun: f64,
    /// City IBS value.
    pub v_ibs_mun: f64,
}

/// Government entity of a consortium share (`<gPercParticipacao>`, 211180).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RtcEnte {
    /// State, by IBGE code (`cUFEnteGov`).
    Uf(String),
    /// City, by IBGE code (`cMunEnteGov`).
    Municipio(String),
    /// The Union (`cUniao` = 91).
    Uniao,
}

/// Share of one entity in a consortium purchase.
#[derive(Debug, Clone)]
pub struct RtcParticipacao {
    /// Entity.
    pub ente: RtcEnte,
    /// Share, in percent.
    pub p_participacao: f64,
}

/// Credit reversal of one item with its reason (`<gCredito>`, 211190).
#[derive(Debug, Clone)]
pub struct RtcEstornoGenericoItem {
    /// Item number.
    pub item: u32,
    /// IBS value.
    pub v_ibs: f64,
    /// CBS value.
    pub v_cbs: f64,
    /// Reason code: 1, 2 or 9.
    pub c_motivo: u8,
    /// Reason description.
    pub x_motivo: String,
}

fn event(
    h: &RtcEventHeader<'_>,
    event_type: u32,
    tp_autor: u8,
    body: &str,
    org_code_override: Option<&str>,
) -> String {
    let c_orgao = get_state_code(h.c_uf).unwrap_or_default();
    let additional = format!(
        "<cOrgaoAutor>{c_orgao}</cOrgaoAutor><tpAutor>{tp_autor}</tpAutor>\
         <verAplic>{}</verAplic>{body}",
        escape_xml(h.ver_aplic)
    );
    build_event_xml_with_org(
        h.access_key,
        event_type,
        h.seq,
        h.tax_id,
        h.environment,
        &additional,
        org_code_override.or(Some(SVRS_ORG_CODE)),
    )
}

/// `<idEvento>` of the event being reversed, on the same NF-e.
fn id_evento(h: &RtcEventHeader<'_>, event_type: u32, ref_seq: u32) -> String {
    format!(
        "<idEvento>{}</idEvento>",
        build_event_id(event_type, h.access_key, ref_seq)
    )
}

fn credit_groups(tag: &str, ibs: &str, cbs: &str, itens: &[RtcCreditoItem]) -> String {
    itens
        .iter()
        .map(|i| {
            format!(
                "<{tag} nItem=\"{}\"><{ibs}>{:.2}</{ibs}><{cbs}>{:.2}</{cbs}></{tag}>",
                i.item, i.v_ibs, i.v_cbs
            )
        })
        .collect()
}

/// Declaração de tributo de bem não internalizado (tpEvento=112124), by the
/// issuer. `itens` is only informed to rectify `gTribRegular` of the NF-e.
pub fn build_rtc_decl_tributo_nao_internalizado(
    header: &RtcEventHeader<'_>,
    itens: &[RtcTribRegularItem],
    org_code_override: Option<&str>,
) -> String {
    let mut body = String::from("<indInternalizacao>0</indInternalizacao>");
    for i in itens {
        body.push_str(&format!(
            "<gTribRegular nItem=\"{}\"><CSTReg>{}</CSTReg><cClassTribReg>{}</cClassTribReg>\
             <pAliqEfetRegIBSUF>{:.4}</pAliqEfetRegIBSUF><vTribRegIBSUF>{:.2}</vTribRegIBSUF>\
             <pAliqEfetRegIBSMun>{:.4}</pAliqEfetRegIBSMun><vTribRegIBSMun>{:.2}</vTribRegIBSMun>\
             <pAliqEfetRegCBS>{:.4}</pAliqEfetRegCBS><vTribRegCBS>{:.2}</vTribRegCBS></gTribRegular>",
            i.item,
            escape_xml(&i.cst),
            escape_xml(&i.c_class_trib),
            i.p_ibs_uf,
            i.v_ibs_uf,
            i.p_ibs_mun,
            i.v_ibs_mun,
            i.p_cbs,
            i.v_cbs
        ));
    }
    event(
        header,
        event_types::RTC_DECL_TRIBUTO_NAO_INTERNALIZADO,
        1,
        &body,
        org_code_override,
    )
}

/// Informação de pagamento antecipado (tpEvento=112160), by the issuer.
pub fn build_rtc_info_pagto_antecipado(
    header: &RtcEventHeader<'_>,
    itens: &[RtcPagAntecipadoItem],
    org_code_override: Option<&str>,
) -> String {
    let mut body = String::new();
    for i in itens {
        body.push_str(&format!("<gPagAntecipado nItem=\"{}\">", i.item));
        for key in &i.ref_nfe {
            body.push_str(&format!(
                "<gRefNFe><refNFe>{}</refNFe></gRefNFe>",
                escape_xml(key)
            ));
        }
        body.push_str("</gPagAntecipado>");
    }
    event(
        header,
        event_types::RTC_INFO_PAGTO_ANTECIPADO,
        1,
        &body,
        org_code_override,
    )
}

/// Estorno de crédito presumido apropriado via nota (tpEvento=211114).
/// `tp_autor`: 1 = issuer (`tpNF=0`), 2 = recipient (`tpNF=1`).
pub fn build_rtc_estorno_cred_presumido_nota(
    header: &RtcEventHeader<'_>,
    tp_autor: u8,
    itens: &[RtcCreditoItem],
    org_code_override: Option<&str>,
) -> String {
    let body = credit_groups("gCredPresOper", "vCredPresIBS", "vCredPresCBS", itens);
    event(
        header,
        event_types::RTC_ESTORNO_CRED_PRESUMIDO_NOTA,
        tp_autor,
        &body,
        org_code_override,
    )
}

/// Estorno de crédito presumido apropriado via evento (tpEvento=211118).
///
/// `ref_seq` is the sequence number of the 211110 event being reversed.
/// `tp_autor`: 1 = issuer (`tpNF=0`), 2 = recipient (`tpNF=1`).
pub fn build_rtc_estorno_cred_presumido_evento(
    header: &RtcEventHeader<'_>,
    tp_autor: u8,
    ref_seq: u32,
    itens: &[RtcCreditoItem],
    org_code_override: Option<&str>,
) -> String {
    let body = id_evento(header, event_types::RTC_SOL_APROP_CRED_PRESUMIDO, ref_seq)
        + &credit_groups("gCredPresOper", "vCredPresIBS", "vCredPresCBS", itens);
    event(
        header,
        event_types::RTC_ESTORNO_CRED_PRESUMIDO_EVENTO,
        tp_autor,
        &body,
        org_code_override,
    )
}

/// Estorno de crédito de combustível (tpEvento=211144), by the recipient.
/// `ref_seq` is the sequence number of the 211140 event being reversed.
pub fn build_rtc_estorno_credito_comb(
    header: &RtcEventHeader<'_>,
    ref_seq: u32,
    itens: &[RtcEstornoCombItem],
    org_code_override: Option<&str>,
) -> String {
    let mut body = id_evento(header, event_types::RTC_APROPRIACAO_CREDITO_COMB, ref_seq);
    for i in itens {
        body.push_str(&format!(
            "<gConsumoComb nItem=\"{}\"><vIBS>{:.2}</vIBS><vCBS>{:.2}</vCBS>\
             <gControleEstoque><qComb>{:.4}</qComb><uComb>{}</uComb></gControleEstoque>\
             </gConsumoComb>",
            i.item,
            i.v_ibs,
            i.v_cbs,
            i.quantidade,
            escape_xml(&i.unidade)
        ));
    }
    event(
        header,
        event_types::RTC_ESTORNO_CREDITO_COMB,
        2,
        &body,
        org_code_override,
    )
}

/// Estorno de crédito de bens e serviços apropriado por solicitação
/// (tpEvento=211154), by the recipient. `ref_seq` is the sequence number of the
/// 211150 event being reversed.
pub fn build_rtc_estorno_credito_bens(
    header: &RtcEventHeader<'_>,
    ref_seq: u32,
    itens: &[RtcCreditoItem],
    org_code_override: Option<&str>,
) -> String {
    let body = id_evento(header, event_types::RTC_APROPRIACAO_CREDITO_BENS, ref_seq)
        + &credit_groups("gCredito", "vCredIBS", "vCredCBS", itens);
    event(
        header,
        event_types::RTC_ESTORNO_CREDITO_BENS,
        2,
        &body,
        org_code_override,
    )
}

/// Estorno de crédito de bens e serviços apropriado automaticamente
/// (tpEvento=211158), by the recipient.
pub fn build_rtc_estorno_credito_bens_automatico(
    header: &RtcEventHeader<'_>,
    itens: &[RtcCreditoItem],
    org_code_override: Option<&str>,
) -> String {
    let body = credit_groups("gCredito", "vCredIBS", "vCredCBS", itens);
    event(
        header,
        event_types::RTC_ESTORNO_CREDITO_BENS_AUTOMATICO,
        2,
        &body,
        org_code_override,
    )
}

/// IBS incidente sobre entrada de bem em área incentivada (tpEvento=211170),
/// by the recipient.
pub fn build_rtc_decl_ibs_entrada_incentivada(
    header: &RtcEventHeader<'_>,
    itens: &[RtcIbsEntradaItem],
    org_code_override: Option<&str>,
) -> String {
    let mut body = String::from("<indInternalizacao>0</indInternalizacao>");
    for i in itens {
        body.push_str(&format!(
            "<gTribIBS nItem=\"{}\"><vBC>{:.2}</vBC><CST>{}</CST><cClassTrib>{}</cClassTrib>\
             <pAliqEfetIBSUF>{:.4}</pAliqEfetIBSUF><vTribIBSUF>{:.2}</vTribIBSUF>\
             <pAliqEfetIBSMun>{:.4}</pAliqEfetIBSMun><vTribIBSMun>{:.2}</vTribIBSMun></gTribIBS>",
            i.item,
            i.v_bc,
            escape_xml(&i.cst),
            escape_xml(&i.c_class_trib),
            i.p_ibs_uf,
            i.v_ibs_uf,
            i.p_ibs_mun,
            i.v_ibs_mun
        ));
    }
    event(
        header,
        event_types::RTC_DECL_IBS_ENTRADA_INCENTIVADA,
        2,
        &body,
        org_code_override,
    )
}

/// Percentuais de participação na aquisição de consórcio (tpEvento=211180), by
/// the recipient. `nOcor` is numbered from the order of `itens`.
pub fn build_rtc_participacao_consorcio(
    header: &RtcEventHeader<'_>,
    itens: &[RtcParticipacao],
    org_code_override: Option<&str>,
) -> String {
    let mut body = String::new();
    for (index, i) in itens.iter().enumerate() {
        let ente = match &i.ente {
            RtcEnte::Uf(code) => format!("<cUFEnteGov>{}</cUFEnteGov>", escape_xml(code)),
            RtcEnte::Municipio(code) => {
                format!("<cMunEnteGov>{}</cMunEnteGov>", escape_xml(code))
            }
            RtcEnte::Uniao => "<cUniao>91</cUniao>".to_string(),
        };
        body.push_str(&format!(
            "<gPercParticipacao nOcor=\"{}\">{ente}<pParticipacao>{:.4}</pParticipacao>\
             </gPercParticipacao>",
            index + 1,
            i.p_participacao
        ));
    }
    event(
        header,
        event_types::RTC_PARTICIPACAO_CONSORCIO,
        2,
        &body,
        org_code_override,
    )
}

/// Estorno de crédito genérico (tpEvento=211190), by the recipient.
pub fn build_rtc_estorno_credito_generico(
    header: &RtcEventHeader<'_>,
    itens: &[RtcEstornoGenericoItem],
    org_code_override: Option<&str>,
) -> String {
    let mut body = String::new();
    for i in itens {
        body.push_str(&format!(
            "<gCredito nItem=\"{}\"><vCredIBS>{:.2}</vCredIBS><vCredCBS>{:.2}</vCredCBS>\
             <cMotivo>{}</cMotivo><xMotivo>{}</xMotivo></gCredito>",
            i.item,
            i.v_ibs,
            i.v_cbs,
            i.c_motivo,
            escape_xml(&i.x_motivo)
        ));
    }
    event(
        header,
        event_types::RTC_ESTORNO_CREDITO_GENERICO,
        2,
        &body,
        org_code_override,
    )
}
