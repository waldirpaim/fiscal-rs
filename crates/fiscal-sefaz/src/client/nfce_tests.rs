use super::{
    SefazClient,
    tests::{TEST_PASSWORD, test_pfx},
};
use crate::request_builders;
use fiscal_core::{FiscalError, types::SefazEnvironment};

// Transporte restrito aos testes: captura a URL já resolvida e o SOAP pronto,
// sem transmitir documentos nem depender da disponibilidade da SEFAZ.
pub(super) struct TestTransport {
    request: std::sync::Mutex<Option<(String, String)>>,
    response: String,
}

impl TestTransport {
    pub(super) fn send(&self, url: &str, envelope: &str) -> String {
        *self.request.lock().unwrap() = Some((url.to_string(), envelope.to_string()));
        self.response.clone()
    }
}

const NFCE_ACCESS_KEY: &str = "41250106157250000116650010000000011000000013";
const CANCEL_RESPONSE: &str = concat!(
    "<retEnvEvento><cStat>128</cStat><retEvento><infEvento>",
    "<cStat>135</cStat><xMotivo>Evento registrado</xMotivo>",
    "<nProt>141250000000017</nProt></infEvento></retEvento></retEnvEvento>"
);

fn nfce_client(response: &str) -> SefazClient {
    let mut client = SefazClient::new(&test_pfx(), TEST_PASSWORD).expect("client builds");
    client.test_transport = Some(TestTransport {
        request: std::sync::Mutex::new(None),
        response: response.to_string(),
    });
    client
}

fn captured_request(client: &SefazClient) -> (String, String) {
    client
        .test_transport
        .as_ref()
        .unwrap()
        .request
        .lock()
        .unwrap()
        .take()
        .unwrap()
}

#[tokio::test]
async fn cancel_nfce_signs_and_routes_the_public_method() {
    let client = nfce_client(CANCEL_RESPONSE);
    // A UF da chave sintética é PR; o dígito verificador também é válido.
    assert_eq!(&NFCE_ACCESS_KEY[20..22], "65");
    for (environment, host) in [
        (
            SefazEnvironment::Homologation,
            "homologacao.nfce.sefa.pr.gov.br",
        ),
        (SefazEnvironment::Production, "nfce.sefa.pr.gov.br"),
    ] {
        let response = client
            .cancel_nfce(
                "PR",
                environment,
                NFCE_ACCESS_KEY,
                "141250000000017",
                "Cancelamento de NFC-e para teste de regressão",
                "06157250000116",
            )
            .await
            .unwrap();
        let (url, envelope) = captured_request(&client);
        assert_eq!(url, format!("https://{host}/nfce/NFeRecepcaoEvento4"));
        assert!(envelope.contains("<tpEvento>110111</tpEvento>"));
        assert!(envelope.contains(&format!("<chNFe>{NFCE_ACCESS_KEY}</chNFe>")));
        assert!(envelope.contains(&format!("<tpAmb>{}</tpAmb>", environment.as_str())));
        assert!(envelope.contains(&response.signed_event_xml));
        assert!(response.signed_event_xml.contains("<Signature"));
        assert!(
            response
                .signed_event_xml
                .contains(&format!("Reference URI=\"#ID110111{NFCE_ACCESS_KEY}01\""))
        );
        let signature = response.signed_event_xml.find("<Signature").unwrap();
        let close = response.signed_event_xml.find("</evento>").unwrap();
        assert!(signature < close);
        assert_eq!(response.status_code, "135");
        assert_eq!(response.status_message, "Evento registrado");
        assert_eq!(response.protocol_number.as_deref(), Some("141250000000017"));
        assert_eq!(response.raw_response, CANCEL_RESPONSE);
    }
}

#[tokio::test]
async fn cancel_nfce_preserves_sefaz_rejection() {
    let raw = "<retEvento><infEvento><cStat>573</cStat><xMotivo>Duplicidade de Evento</xMotivo></infEvento></retEvento>";
    let client = nfce_client(raw);
    let response = client
        .cancel_nfce(
            "PR",
            SefazEnvironment::Homologation,
            NFCE_ACCESS_KEY,
            "141250000000017",
            "Cancelamento de NFC-e para teste de regressão",
            "06157250000116",
        )
        .await
        .unwrap();
    assert_eq!(response.status_code, "573");
    assert_eq!(response.status_message, "Duplicidade de Evento");
    assert_eq!(response.protocol_number, None);
    assert_eq!(response.raw_response, raw);
}

#[tokio::test]
async fn cancel_nfce_rejects_malformed_response() {
    let client = nfce_client("<retEvento/>");
    let result = client
        .cancel_nfce(
            "PR",
            SefazEnvironment::Homologation,
            NFCE_ACCESS_KEY,
            "141250000000017",
            "Cancelamento de NFC-e para teste de regressão",
            "06157250000116",
        )
        .await;
    assert!(matches!(result, Err(FiscalError::XmlParsing(_))));
}

#[tokio::test]
async fn inutilize_nfce_routes_and_preserves_signed_xml() {
    let raw = "<retInutNFe><infInut><cStat>102</cStat><xMotivo>Inutilizacao homologada</xMotivo></infInut></retInutNFe>";
    let client = nfce_client(raw);
    for (environment, host) in [
        (
            SefazEnvironment::Homologation,
            "homologacao.nfce.sefa.pr.gov.br",
        ),
        (SefazEnvironment::Production, "nfce.sefa.pr.gov.br"),
    ] {
        let unsigned = request_builders::build_inutilizacao_request(
            26,
            "06157250000116",
            "65",
            1,
            100,
            110,
            "Faixa não utilizada para teste de regressão",
            environment,
            "PR",
        );
        let signed = fiscal_crypto::certificate::sign_inutilizacao_xml(
            &unsigned,
            &client.private_key,
            &client.certificate,
        )
        .unwrap();
        let response = client
            .inutilize_nfce("PR", environment, &signed)
            .await
            .unwrap();
        let (url, envelope) = captured_request(&client);
        assert_eq!(url, format!("https://{host}/nfce/NFeInutilizacao4"));
        assert!(envelope.contains(&signed));
        assert!(envelope.contains("<mod>65</mod>"));
        assert!(envelope.contains("<nNFIni>100</nNFIni><nNFFin>110</nNFFin>"));
        assert_eq!(response, raw);
    }
}

// ── Eventos no Ambiente Nacional (manifestação do destinatário) ─────────────

const NFE_ACCESS_KEY: &str = "41250106157250000116550010000000011000000013";
const MANIFEST_RESPONSE: &str = concat!(
    "<retEnvEvento><idLote>1</idLote><cStat>128</cStat><retEvento><infEvento>",
    "<cStat>135</cStat><xMotivo>Evento registrado e vinculado a NF-e</xMotivo>",
    "<nProt>891250000000017</nProt></infEvento></retEvento></retEnvEvento>"
);

#[tokio::test]
async fn manifest_returns_the_signed_event_and_the_raw_response() {
    let client = nfce_client(MANIFEST_RESPONSE);
    for (environment, host) in [
        (SefazEnvironment::Homologation, "hom1.nfe.fazenda.gov.br"),
        (SefazEnvironment::Production, "www.nfe.fazenda.gov.br"),
    ] {
        let response = client
            .manifest(
                environment,
                NFE_ACCESS_KEY,
                "210210",
                None,
                1,
                "06157250000116",
            )
            .await
            .unwrap();
        let (url, envelope) = captured_request(&client);
        assert_eq!(
            url,
            format!("https://{host}/NFeRecepcaoEvento4/NFeRecepcaoEvento4.asmx")
        );
        assert!(envelope.contains("<tpEvento>210210</tpEvento>"));
        assert!(envelope.contains("<cOrgao>91</cOrgao>"));
        assert!(envelope.contains(&response.signed_event_xml));
        assert!(response.signed_event_xml.contains("<Signature"));
        assert!(
            response
                .signed_event_xml
                .contains(&format!("Reference URI=\"#ID210210{NFE_ACCESS_KEY}01\""))
        );
        assert_eq!(response.status_code, "135");
        assert_eq!(response.protocol_number.as_deref(), Some("891250000000017"));
        assert_eq!(response.raw_response, MANIFEST_RESPONSE);
    }
}

#[tokio::test]
async fn manifest_batch_returns_the_signed_events_and_the_raw_response() {
    let client = nfce_client(MANIFEST_RESPONSE);
    let events = [
        request_builders::EventItem {
            access_key: NFE_ACCESS_KEY.to_string(),
            event_type: 210210,
            seq: 1,
            tax_id: "06157250000116".to_string(),
            additional_tags: String::new(),
        },
        request_builders::EventItem {
            access_key: NFE_ACCESS_KEY.to_string(),
            event_type: 210200,
            seq: 1,
            tax_id: "06157250000116".to_string(),
            additional_tags: String::new(),
        },
    ];
    let response = client
        .manifest_batch(SefazEnvironment::Homologation, &events, Some("7"))
        .await
        .unwrap();
    let (url, envelope) = captured_request(&client);
    assert_eq!(
        url,
        "https://hom1.nfe.fazenda.gov.br/NFeRecepcaoEvento4/NFeRecepcaoEvento4.asmx"
    );
    assert!(envelope.contains(&response.signed_event_xml));
    assert_eq!(
        response
            .signed_event_xml
            .matches("<SignatureValue>")
            .count(),
        2
    );
    assert_eq!(response.raw_response, MANIFEST_RESPONSE);
}

/// Chave sintética de MT (NF-e), com CNPJ numérico.
const MT_KEY: &str = "51261111222333000181550010000007801000001237";

#[tokio::test]
async fn rtc_events_go_to_svrs_with_org_92_and_return_the_signed_xml() {
    let client = nfce_client(CANCEL_RESPONSE);
    for (environment, host) in [
        (
            SefazEnvironment::Homologation,
            "nfe-homologacao.svrs.rs.gov.br",
        ),
        (SefazEnvironment::Production, "nfe.svrs.rs.gov.br"),
    ] {
        let response = client
            .rtc_info_pagto_integral("MT", environment, MT_KEY, 1, "11222333000181", 1, "teste")
            .await
            .unwrap();
        let (url, envelope) = captured_request(&client);
        assert_eq!(
            url,
            format!("https://{host}/ws/recepcaoevento/recepcaoevento4.asmx")
        );
        assert!(envelope.contains("<cOrgao>92</cOrgao>"), "{envelope}");
        assert!(
            envelope.contains("<cOrgaoAutor>51</cOrgaoAutor>"),
            "{envelope}"
        );
        assert!(response.signed_event_xml.contains("<Signature"));
        assert!(envelope.contains(&response.signed_event_xml));
        assert_eq!(response.raw_response, CANCEL_RESPONSE);
    }
}

#[tokio::test]
async fn rtc_cancel_of_211122_goes_to_the_national_environment() {
    let client = nfce_client(CANCEL_RESPONSE);
    for (event, org, host) in [
        ("211122", "91", "nfe.fazenda.gov.br"),
        ("112130", "92", "nfe.svrs.rs.gov.br"),
    ] {
        let response = client
            .rtc_cancela_evento(
                "MT",
                SefazEnvironment::Production,
                MT_KEY,
                1,
                "11222333000181",
                "teste",
                event,
                "151260000000001",
            )
            .await
            .unwrap();
        let (url, envelope) = captured_request(&client);
        assert!(url.contains(host), "{url}");
        assert!(envelope.contains(&format!("<cOrgao>{org}</cOrgao>")));
        assert!(response.signed_event_xml.contains("<Signature"));
    }
}

#[tokio::test]
async fn conciliacao_routes_by_model() {
    let client = nfce_client(CANCEL_RESPONSE);
    for (model, uf, key, host, org) in [
        (55, "MT", MT_KEY, "nfe.svrs.rs.gov.br", "92"),
        (65, "PR", NFCE_ACCESS_KEY, "nfce.sefa.pr.gov.br", "41"),
    ] {
        client
            .conciliacao(
                uf,
                SefazEnvironment::Production,
                model,
                key,
                "teste",
                &[],
                true,
                Some("151260000000001"),
                1,
                "11222333000181",
            )
            .await
            .unwrap();
        let (url, envelope) = captured_request(&client);
        assert!(url.contains(host), "{url}");
        assert!(envelope.contains(&format!("<cOrgao>{org}</cOrgao>")));
    }
}

#[tokio::test]
async fn delivery_events_return_the_signed_xml() {
    let client = nfce_client(CANCEL_RESPONSE);
    let response = client
        .cancel_comprovante_entrega(
            SefazEnvironment::Homologation,
            MT_KEY,
            "teste",
            "151260000000001",
            "MT",
            1,
            "11222333000181",
        )
        .await
        .unwrap();
    let (_, envelope) = captured_request(&client);
    assert!(response.signed_event_xml.contains("<Signature"));
    assert!(envelope.contains(&response.signed_event_xml));
    assert_eq!(response.raw_response, CANCEL_RESPONSE);
}

#[tokio::test]
async fn rtc_events_refuse_an_authorizer_as_the_author_state() {
    let client = nfce_client(CANCEL_RESPONSE);
    for uf in ["SVRS", "AN", "XX"] {
        for event in ["112130", "211122"] {
            let result = client
                .rtc_cancela_evento(
                    uf,
                    SefazEnvironment::Homologation,
                    MT_KEY,
                    1,
                    "11222333000181",
                    "teste",
                    event,
                    "151260000000001",
                )
                .await;
            assert!(
                matches!(result, Err(FiscalError::InvalidStateCode(_))),
                "{uf} {event}"
            );
        }
    }
    // Nada foi enviado.
    let transport = client.test_transport.as_ref().unwrap();
    assert!(transport.request.lock().unwrap().is_none());
}

#[tokio::test]
async fn rtc_211122_goes_to_the_national_environment_and_211134_to_svrs() {
    let client = nfce_client(CANCEL_RESPONSE);
    client
        .rtc_apropriacao_cred_cbs_devolucao(
            "MT",
            SefazEnvironment::Production,
            MT_KEY,
            1,
            "11222333000181",
            2,
            "teste",
            &[request_builders::RtcCreditoCbsItem {
                item: 1,
                v_cred_cbs: 9.25,
            }],
        )
        .await
        .unwrap();
    let (url, envelope) = captured_request(&client);
    assert!(url.contains("nfe.fazenda.gov.br"), "{url}");
    assert!(envelope.contains("<cOrgao>91</cOrgao>"));
    assert!(envelope.contains("<tpEvento>211122</tpEvento>"));

    client
        .rtc_aceite_credito(
            "MT",
            SefazEnvironment::Production,
            MT_KEY,
            1,
            "11222333000181",
            "teste",
            1,
        )
        .await
        .unwrap();
    let (url, envelope) = captured_request(&client);
    assert!(url.contains("nfe.svrs.rs.gov.br"), "{url}");
    assert!(envelope.contains("<cOrgao>92</cOrgao>"));
    assert!(envelope.contains("<tpEvento>211134</tpEvento>"));
}

#[tokio::test]
async fn rtc_211122_refuses_an_authorizer_as_the_author_state() {
    let client = nfce_client(CANCEL_RESPONSE);
    for uf in ["SVRS", "AN", "XX"] {
        let result = client
            .rtc_apropriacao_cred_cbs_devolucao(
                uf,
                SefazEnvironment::Homologation,
                MT_KEY,
                1,
                "11222333000181",
                2,
                "teste",
                &[],
            )
            .await;
        assert!(
            matches!(result, Err(FiscalError::InvalidStateCode(_))),
            "{uf}"
        );
    }
    // Nada foi enviado.
    let transport = client.test_transport.as_ref().unwrap();
    assert!(transport.request.lock().unwrap().is_none());
}

#[tokio::test]
async fn rtc_stage_two_events_are_signed_and_sent_to_svrs() {
    let client = nfce_client(CANCEL_RESPONSE);
    let header = request_builders::RtcEventHeader {
        access_key: MT_KEY,
        seq: 1,
        environment: SefazEnvironment::Production,
        tax_id: "11222333000181",
        c_uf: "MT",
        ver_aplic: "teste",
    };
    let response = client
        .rtc_estorno_credito_bens_automatico(
            &header,
            &[request_builders::RtcCreditoItem {
                item: 1,
                v_ibs: 1.0,
                v_cbs: 1.0,
            }],
        )
        .await
        .unwrap();
    let (url, envelope) = captured_request(&client);
    assert!(url.contains("nfe.svrs.rs.gov.br"), "{url}");
    assert!(envelope.contains("<tpEvento>211158</tpEvento>"));
    assert!(!response.signed_event_xml.is_empty());
}

#[tokio::test]
async fn rtc_stage_two_events_refuse_empty_groups() {
    let client = nfce_client(CANCEL_RESPONSE);
    let header = request_builders::RtcEventHeader {
        access_key: MT_KEY,
        seq: 1,
        environment: SefazEnvironment::Homologation,
        tax_id: "11222333000181",
        c_uf: "MT",
        ver_aplic: "teste",
    };
    let no_reference = [request_builders::RtcPagAntecipadoItem {
        item: 1,
        ref_nfe: Vec::new(),
    }];
    for result in [
        client
            .rtc_estorno_credito_bens_automatico(&header, &[])
            .await,
        client.rtc_participacao_consorcio(&header, &[]).await,
        client
            .rtc_info_pagto_antecipado(&header, &no_reference)
            .await,
    ] {
        assert!(matches!(
            result,
            Err(FiscalError::MissingRequiredField { .. })
        ));
    }
    // Nada foi enviado.
    let transport = client.test_transport.as_ref().unwrap();
    assert!(transport.request.lock().unwrap().is_none());
}
