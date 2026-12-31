//! What the right button offers.
use super::{Cx, Model};
use crate::act::{Act, Choice, Panel, Tab};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::Page;
use smoothly_compose::TextStyle;
use smoothly_core::rect;
use smoothly_core::settings::Island;
use smoothly_core::theme::ISLAND_PAD;
use smoothly_core::update::State;
use smoothly_platform::util;

#[derive(Clone, Debug, PartialEq)]
pub enum Of {
    App(String),
    /// The Start button: the tools of Windows.
    Start(Ties),
    /// The bar itself, at an island.
    Bar(Ties),
}
/// What the island could share its glass with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ties {
    pub screen: isize,
    pub island: Option<Island>,
    /// Its neighbours on glass of their own, to the left and to the right.
    pub beside: Vec<Island>,
    /// How many there are on its glass.
    pub together: usize,
    /// It is not the only one, so the bar can do without it.
    pub spare: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub of: Of,
    /// Its middle along the edge of the bar, in units of the screen.
    pub x: f32,
    /// Where it ends towards that edge.
    pub bottom: f32,
}

/// The window of Windows that runs what is typed.
const RUN: &str = "shell:::{2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}";
const WIDTH: f32 = 272.0;
const ROW: f32 = 36.0;

fn take_off(ties: &Ties) -> Option<(Icon, String, Act)> {
    let i = ties.island.filter(|_| ties.spare)?;
    let name = super::options::called(i).1;
    Some((Icon::Close, t(format!("Quitar {name}"), format!("Remove {name}")), Act::TakeOff(ties.screen, i)))
}
fn rows(m: &Model, of: &Of) -> Vec<(Icon, String, Act)> {
    if let Of::Start(ties) = of {
        let tool = |file: &str| Act::Open(util::system(file));
        let mut out = vec![
            (Icon::Terminal, "Terminal".into(), Act::Terminal(false)),
            (Icon::Shield, t("Terminal (administrador)", "Terminal (admin)").into(), Act::Terminal(true)),
            (Icon::Pulse, t("Administrador de tareas", "Task Manager").into(), Act::TaskManager),
            (Icon::Mixer, t("Administrador de dispositivos", "Device Manager").into(), tool("devmgmt.msc")),
            (Icon::Disk, t("Administración de discos", "Disk Management").into(), tool("diskmgmt.msc")),
            (Icon::Right, t("Ejecutar…", "Run…").into(), Act::Open(RUN.into())),
            (Icon::Gear, t("Configuración de Windows", "Windows settings").into(), Act::Open("ms-settings:".into())),
            (Icon::Settings, t("Ajustes de Smoothly", "Smoothly settings").into(), Act::Toggle(Panel::Settings)),
        ];
        out.extend(take_off(ties));
        return out;
    }
    if let Of::Bar(ties) = of {
        let mut out = vec![];
        if let Some(own) = ties.island {
            for i in &ties.beside {
                let name = super::options::called(*i).1;
                out.push((Icon::Link, t(format!("Unir con {name}"), format!("Join with {name}")), Act::Join(ties.screen, own, *i)));
            }
            if ties.together > 1 {
                out.push((Icon::Cut, t("Separar esta isla", "Give it its own glass").into(), Act::Split(ties.screen, own)));
            }
            if ties.together > 2 {
                out.push((Icon::Cut, t("Separar todas", "Part all of them").into(), Act::Scatter(ties.screen, own)));
            }
        }
        if let Some(tab) = ties.island.and_then(super::options::about) {
            let name = super::options::called(ties.island.unwrap_or(Island::Start)).1;
            out.push((Icon::Settings, t(format!("Ajustes de {name}"), format!("Settings of {name}")), Act::Settings(tab)));
        }
        out.extend(take_off(ties));
        if let State::Ready(v) = m.update {
            out.push((Icon::Download, t(format!("Actualizar a la versión {v}"), format!("Update to version {v}")), Act::Update));
        }
        let hides = if m.settings.hide.on { (Icon::Pin, t("Dejar siempre a la vista", "Always keep in sight")) } else { (Icon::Eye, t("Ocultar automáticamente", "Hide automatically")) };
        out.push((hides.0, hides.1.into(), Act::Choose(Choice::HideOn)));
        out.extend([
            (Icon::Bar, t("Mover la barra", "Move the bar").into(), Act::Settings(Tab::Place)),
            (Icon::Apps, t("Organizar islas", "Arrange islands").into(), Act::Settings(Tab::Islands)),
            (Icon::Pulse, t("Administrador de tareas", "Task Manager").into(), Act::TaskManager),
            (Icon::Settings, t("Ajustes de Smoothly", "Smoothly settings").into(), Act::Settings(Tab::Look)),
            (Icon::Power, t("Salir de Smoothly", "Quit Smoothly").into(), Act::Quit),
        ]);
        return out;
    }
    let Of::App(id) = of else { return vec![] };
    let open = m.apps.windows_of(id).len();
    let pinned = m.apps.pins(m.settings.bar.pins.as_ref()).contains(id);
    let mut out = vec![(Icon::Plus, if open > 0 { t("Abrir otra vez", "Open again") } else { t("Abrir", "Open") }.to_string(), Act::Another(id.clone()))];
    // Apps from the store never run with the rights of an administrator.
    if !id.contains('!') && !id.starts_with("steam:") {
        out.push((Icon::Shield, t("Abrir como administrador", "Run as administrator").into(), Act::Admin(id.clone())));
    }
    out.push((Icon::Pin, if pinned { t("Quitar de la barra", "Unpin from the bar") } else { t("Fijar en la barra", "Pin to the bar") }.into(), Act::Pin(id.clone())));
    out.push(super::badges::entry(m, id));
    match open {
        0 => {}
        1 => out.push((Icon::Close, t("Cerrar la ventana", "Close the window").into(), Act::CloseApp(id.clone()))),
        n => out.push((Icon::Close, t(format!("Cerrar las {n} ventanas"), format!("Close {n} windows")), Act::CloseApp(id.clone()))),
    }
    out
}

pub fn page<'a>(cx: Cx<'a>, of: &Of) -> Page<'a> {
    let mut page = Page::new(WIDTH, 0.0);
    let mut y = ISLAND_PAD;
    if let Of::App(id) = of {
        let (art, name) = (cx.m.pictures.art(id), cx.m.apps.name(id));
        page.part(rect(ISLAND_PAD, y, WIDTH - 2.0 * ISLAND_PAD, ROW), (art.key(), name.clone()), move |ui| {
            let a = ui.area();
            ui.art(&art, rect(12.0, 8.0, 20.0, 20.0), ui.t.r.upto(6.0));
            ui.text(&name, rect(42.0, 0.0, a.w - 54.0, a.h), TextStyle::new(13.0, 600, ui.t.text));
        });
        y += ROW + ISLAND_PAD;
        page.part(rect(0.0, y - 1.0, WIDTH, 1.0), "line", |ui| ui.p.fill(ui.area(), 0.0, ui.t.rule));
        y += ISLAND_PAD;
    }
    for (icon, label, act) in rows(cx.m, of) {
        page.part(rect(ISLAND_PAD, y, WIDTH - 2.0 * ISLAND_PAD, ROW), (icon, label.clone()), move |ui| {
            let a = ui.area();
            ui.icon(icon, rect(13.0, 0.0, 18.0, a.h), 18.0, ui.t.dim);
            ui.text(&label, rect(42.0, 0.0, a.w - 54.0, a.h), TextStyle::new(13.0, 400, ui.t.text));
            ui.zone(a, ui.t.r.button, act.clone(), &label);
        });
        y += ROW;
    }
    page.h = y + ISLAND_PAD;
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use smoothly_core::settings::Settings;
    #[test]
    fn an_island_can_be_taken_off_unless_it_is_the_last() {
        let m = Model::new(Settings::default());
        let ties = |spare| Ties { screen: 1, island: Some(Island::Clock), spare, ..Default::default() };
        let offers = |of: Of| rows(&m, &of).iter().any(|r| r.2 == Act::TakeOff(1, Island::Clock));
        assert!(offers(Of::Bar(ties(true))) && !offers(Of::Bar(ties(false))) && !offers(Of::Bar(Ties::default())));
        assert!(offers(Of::Start(ties(true))) && !offers(Of::Start(ties(false))));
    }
    #[test]
    fn it_offers_only_what_is_possible() {
        let mut m = Model::new(Settings::default());
        let acts = |m: &Model, id: &str| rows(m, &Of::App(id.into())).into_iter().map(|r| r.2).collect::<Vec<_>>();
        assert_eq!(acts(&m, "Store!App"), [Act::Another("Store!App".into()), Act::Pin("Store!App".into()), Act::Badge("Store!App".into())]);
        let win = |h| smoothly_platform::wins::Win { hwnd: h, ..Default::default() };
        m.apps.windows = vec![win(1), win(2)];
        m.apps.owner = [(1, r"C:\a.exe".to_string()), (2, r"C:\a.exe".to_string())].into();
        assert_eq!(acts(&m, r"C:\a.exe").last(), Some(&Act::CloseApp(r"C:\a.exe".into())));
        assert_eq!(acts(&m, r"C:\a.exe").len(), 5);
    }
}
