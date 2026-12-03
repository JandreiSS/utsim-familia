//! O cabeçalho igual em todas as telas de trabalho dos apps: o título, o selo da origem dos
//! dados (quando a tela tem uma só) e uma linha sobre o que a tela faz.

use egui::{Color32, Frame, Margin, RichText, Stroke, Ui};

/// Desenha o cabeçalho da tela. `selo` é o texto e a cor do selo da origem, como
/// `("Simulado", âmbar)`; o texto sai em maiúsculas.
pub fn tela(ui: &mut Ui, titulo: &str, explicacao: &str, selo: Option<(&str, Color32)>) {
    ui.horizontal(|ui| {
        ui.heading(titulo);
        if let Some((texto, cor)) = selo {
            Frame::new()
                .stroke(Stroke::new(1.0, cor))
                .corner_radius(4)
                .inner_margin(Margin::symmetric(6, 1))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(texto.to_uppercase())
                            .small()
                            .strong()
                            .color(cor),
                    );
                });
        }
    });
    ui.label(RichText::new(explicacao).color(ui.visuals().weak_text_color()));
    ui.add_space(6.0);
}

#[cfg(test)]
mod tests {
    #[test]
    fn mostra_titulo_explicacao_e_selo() {
        let ctx = egui::Context::default();
        let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| {
            super::tela(
                ui,
                "Postos",
                "O que a tela faz.",
                Some(("Simulado", egui::Color32::RED)),
            );
        });
        saida.textures_delta.clear();
        let textos: Vec<String> = saida
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        assert!(textos.iter().any(|t| t == "Postos"), "{textos:?}");
        assert!(
            textos.iter().any(|t| t == "O que a tela faz."),
            "{textos:?}"
        );
        assert!(textos.iter().any(|t| t == "SIMULADO"), "{textos:?}");
    }
}
