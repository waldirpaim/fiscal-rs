//! RTC events of stage 2 of NT 2026.011 (from 08/03/2027 in homologation).
//!
//! `header.c_uf` is the author's state; all of them are sent to SVRS.

use fiscal_core::FiscalError;

use crate::request_builders::{
    self, RtcCreditoItem, RtcEstornoCombItem, RtcEstornoGenericoItem, RtcEventHeader,
    RtcIbsEntradaItem, RtcPagAntecipadoItem, RtcParticipacao, RtcTribRegularItem,
};
use crate::response_parsers::CancellationResponse;

use super::SefazClient;

/// The required group of an event cannot be empty: SEFAZ would reject it (215).
fn ensure_not_empty<T>(list: &[T], group: &str) -> Result<(), FiscalError> {
    if list.is_empty() {
        return Err(FiscalError::MissingRequiredField {
            field: group.to_string(),
        });
    }
    Ok(())
}

impl SefazClient {
    /// RTC: Declaracao de tributo de bem nao internalizado (tpEvento=112124).
    pub async fn rtc_decl_tributo_nao_internalizado(
        &self,
        header: &RtcEventHeader<'_>,
        itens: &[RtcTribRegularItem],
    ) -> Result<CancellationResponse, FiscalError> {
        let xml = request_builders::build_rtc_decl_tributo_nao_internalizado(header, itens, None);
        self.send_rtc_event(header.c_uf, header.environment, &xml)
            .await
    }

    /// RTC: Informacao de pagamento antecipado (tpEvento=112160).
    pub async fn rtc_info_pagto_antecipado(
        &self,
        header: &RtcEventHeader<'_>,
        itens: &[RtcPagAntecipadoItem],
    ) -> Result<CancellationResponse, FiscalError> {
        ensure_not_empty(itens, "gPagAntecipado")?;
        for item in itens {
            ensure_not_empty(&item.ref_nfe, "gRefNFe")?;
        }
        let xml = request_builders::build_rtc_info_pagto_antecipado(header, itens, None);
        self.send_rtc_event(header.c_uf, header.environment, &xml)
            .await
    }

    /// RTC: Estorno de credito presumido apropriado via nota (tpEvento=211114).
    pub async fn rtc_estorno_cred_presumido_nota(
        &self,
        header: &RtcEventHeader<'_>,
        tp_autor: u8,
        itens: &[RtcCreditoItem],
    ) -> Result<CancellationResponse, FiscalError> {
        ensure_not_empty(itens, "itens")?;
        let xml =
            request_builders::build_rtc_estorno_cred_presumido_nota(header, tp_autor, itens, None);
        self.send_rtc_event(header.c_uf, header.environment, &xml)
            .await
    }

    /// RTC: Estorno de credito presumido apropriado via evento (tpEvento=211118). `ref_seq` is the sequence of the 211110 event.
    pub async fn rtc_estorno_cred_presumido_evento(
        &self,
        header: &RtcEventHeader<'_>,
        tp_autor: u8,
        ref_seq: u32,
        itens: &[RtcCreditoItem],
    ) -> Result<CancellationResponse, FiscalError> {
        ensure_not_empty(itens, "itens")?;
        let xml = request_builders::build_rtc_estorno_cred_presumido_evento(
            header, tp_autor, ref_seq, itens, None,
        );
        self.send_rtc_event(header.c_uf, header.environment, &xml)
            .await
    }

    /// RTC: Estorno de credito de combustivel (tpEvento=211144). `ref_seq` is the sequence of the 211140 event.
    pub async fn rtc_estorno_credito_comb(
        &self,
        header: &RtcEventHeader<'_>,
        ref_seq: u32,
        itens: &[RtcEstornoCombItem],
    ) -> Result<CancellationResponse, FiscalError> {
        ensure_not_empty(itens, "gConsumoComb")?;
        let xml = request_builders::build_rtc_estorno_credito_comb(header, ref_seq, itens, None);
        self.send_rtc_event(header.c_uf, header.environment, &xml)
            .await
    }

    /// RTC: Estorno de credito de bens apropriado por solicitacao (tpEvento=211154). `ref_seq` is the sequence of the 211150 event.
    pub async fn rtc_estorno_credito_bens(
        &self,
        header: &RtcEventHeader<'_>,
        ref_seq: u32,
        itens: &[RtcCreditoItem],
    ) -> Result<CancellationResponse, FiscalError> {
        ensure_not_empty(itens, "itens")?;
        let xml = request_builders::build_rtc_estorno_credito_bens(header, ref_seq, itens, None);
        self.send_rtc_event(header.c_uf, header.environment, &xml)
            .await
    }

    /// RTC: Estorno de credito de bens apropriado automaticamente (tpEvento=211158).
    pub async fn rtc_estorno_credito_bens_automatico(
        &self,
        header: &RtcEventHeader<'_>,
        itens: &[RtcCreditoItem],
    ) -> Result<CancellationResponse, FiscalError> {
        ensure_not_empty(itens, "itens")?;
        let xml = request_builders::build_rtc_estorno_credito_bens_automatico(header, itens, None);
        self.send_rtc_event(header.c_uf, header.environment, &xml)
            .await
    }

    /// RTC: IBS sobre entrada de bem em area incentivada (tpEvento=211170).
    pub async fn rtc_decl_ibs_entrada_incentivada(
        &self,
        header: &RtcEventHeader<'_>,
        itens: &[RtcIbsEntradaItem],
    ) -> Result<CancellationResponse, FiscalError> {
        ensure_not_empty(itens, "gTribIBS")?;
        let xml = request_builders::build_rtc_decl_ibs_entrada_incentivada(header, itens, None);
        self.send_rtc_event(header.c_uf, header.environment, &xml)
            .await
    }

    /// RTC: Percentuais de participacao em consorcio (tpEvento=211180).
    pub async fn rtc_participacao_consorcio(
        &self,
        header: &RtcEventHeader<'_>,
        itens: &[RtcParticipacao],
    ) -> Result<CancellationResponse, FiscalError> {
        ensure_not_empty(itens, "gPercParticipacao")?;
        let xml = request_builders::build_rtc_participacao_consorcio(header, itens, None);
        self.send_rtc_event(header.c_uf, header.environment, &xml)
            .await
    }

    /// RTC: Estorno de credito generico (tpEvento=211190).
    pub async fn rtc_estorno_credito_generico(
        &self,
        header: &RtcEventHeader<'_>,
        itens: &[RtcEstornoGenericoItem],
    ) -> Result<CancellationResponse, FiscalError> {
        ensure_not_empty(itens, "itens")?;
        let xml = request_builders::build_rtc_estorno_credito_generico(header, itens, None);
        self.send_rtc_event(header.c_uf, header.environment, &xml)
            .await
    }
}
