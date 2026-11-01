//! Paleta, tipografía y estilo de egui de la interfaz.
//!
//! Fondo casi negro, contenido en tarjetas redondeadas ligeramente más claras, acento verde
//! y una tipografía geométrica del sistema con familia negrita propia para los títulos.
//!
//! SpotPlayer: los colores son variables con nombre y viven aquí. Cambiar un valor lo cambia en
//! toda la interfaz; las vistas usan los nombres, nunca un color escrito a mano. Las vistas
//! nuevas usan `sp` (los colores de las maquetas fijadas, `mockup/locked/README.md`); las de
//! Nanofy que sobreviven conservan su juego de colores con nombre hasta que una entrega las
//! rehaga, y entonces pasan aquí. No son colores del tema (y pueden ir escritos): el blanco que
//! deja una textura tal cual, el color de relleno al medir un texto, las máscaras de los iconos y
//! los tonos que salen de una portada.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke};

use crate::config::Theme;

/// El acento: botones de reproducir, interruptores encendidos, enlaces, lo que suena.
pub const ACCENT: Color32 = Color32::from_rgb(30, 215, 96);
/// El acento apagado: fondo de las portadas que aún no han llegado.
pub const ACCENT_DIM: Color32 = Color32::from_rgb(20, 90, 50);
/// Texto e iconos sobre un relleno de acento.
pub const ON_ACCENT: Color32 = Color32::BLACK;
/// Errores y avisos graves.
pub const DANGER: Color32 = Color32::from_rgb(240, 90, 90);
/// Información neutra (p. ej. reproduciendo en otro dispositivo).
pub const INFO: Color32 = Color32::from_rgb(70, 140, 255);
/// Cuánto se aclara hacia el blanco un control relleno de acento bajo el ratón.
pub const HOVER_LIFT: f32 = 0.12;

/// `c` aclarado `t` hacia el blanco.
pub fn lift(c: Color32, t: f32) -> Color32 {
    c.lerp_to_gamma(Color32::WHITE, t)
}

/// Un relleno de acento bajo el ratón.
pub fn hover_lift(c: Color32) -> Color32 {
    lift(c, HOVER_LIFT)
}

/// Los colores de SpotPlayer, los de las maquetas fijadas (nombres de `mockup/locked/README.md`
/// en mayúsculas). Solo oscuro, como las maquetas. Amarillo = lo que suena; azul = la selección
/// de la lista que tiene el foco, y nada más.
#[allow(dead_code)]
pub mod sp {
    use egui::Color32;

    /// Lo que suena, el relleno del avance y del volumen, los conmutadores encendidos.
    pub const ACCENT_PLAYING: Color32 = Color32::from_rgb(0xf2, 0xd2, 0x1b);
    /// The heart on a liked song, in every song list and on the control bar. The same yellow as
    /// `ACCENT_PLAYING` for now, named on its own so it can be retuned.
    pub const ACCENT_LIKED: Color32 = Color32::from_rgb(0xf2, 0xd2, 0x1b);
    /// La franja de la selección en la lista que tiene el foco.
    pub const ACCENT_SELECTION: Color32 = Color32::from_rgb(0x21, 0x39, 0x5b);
    pub const SELECTION_TEXT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
    pub const SELECTION_TEXT_SECONDARY: Color32 = Color32::from_rgb(0xa9, 0xbd, 0xd8);
    /// La selección de una lista sin el foco; el elemento actual de la barra lateral y del índice
    /// de artistas.
    pub const SELECTION_INACTIVE: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
    pub const MENU_HOVER: Color32 = Color32::from_rgb(0x40, 0x40, 0x40);
    /// A song row under the pointer, on the page (`SURFACE_MAIN`): visible but quiet. Both
    /// selections win over it.
    pub const ROW_HOVER: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
    /// The same in the dock, whose surface (`SURFACE_DOCK`) is already `ROW_HOVER`'s gray.
    pub const ROW_HOVER_DOCK: Color32 = Color32::from_rgb(0x2f, 0x2f, 0x2f);
    /// Títulos de canción y texto principal.
    pub const TEXT: Color32 = Color32::from_rgb(0xec, 0xec, 0xec);
    /// Artistas, álbumes, duraciones.
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xa8, 0xa8, 0xa8);
    /// Años, cuentas, cabeceras de columna, números de pista.
    pub const TEXT_TERTIARY: Color32 = Color32::from_rgb(0x87, 0x87, 0x87);
    pub const SURFACE_MAIN: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1c);
    pub const SURFACE_SIDE: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
    pub const SURFACE_DOCK: Color32 = Color32::from_rgb(0x27, 0x27, 0x27);
    pub const SURFACE_BAR: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
    pub const SURFACE_CONTROLS: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
    pub const SURFACE_SEEK: Color32 = Color32::from_rgb(0x1b, 0x1b, 0x1b);
    pub const SURFACE_POPUP: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
    /// Separadores de filas y secciones.
    pub const LINE: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
    /// Bordes de panel y divisiones de las celdas de la barra de control.
    pub const DIVIDER: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);

    // --- Barra de título
    /// Celdas de la barra de título: el menú de la app y los botones de la ventana.
    pub const SURFACE_CELL: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
    pub const WINDOW_BUTTON_HOVER: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
    pub const WINDOW_CLOSE_HOVER: Color32 = Color32::from_rgb(0xc4, 0x2b, 0x1c);
    pub const APP_NAME: Color32 = Color32::from_rgb(0xc9, 0xc9, 0xc9);
    /// Dónde estás, junto a atrás y adelante.
    pub const CRUMB: Color32 = Color32::from_rgb(0xf0, 0xf0, 0xf0);
    pub const TITLE_SEPARATOR: Color32 = Color32::from_rgb(0x44, 0x44, 0x44);
    pub const SEARCH_FIELD: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x2c);
    pub const SEARCH_FIELD_FOCUS: Color32 = Color32::from_rgb(0x7a, 0x7a, 0x7a);

    // --- Iconos y controles
    pub const ICON: Color32 = Color32::from_rgb(0xc9, 0xc9, 0xc9);
    pub const ICON_DIM: Color32 = Color32::from_rgb(0x8a, 0x8a, 0x8a);
    pub const ICON_DISABLED: Color32 = Color32::from_rgb(0x5a, 0x5a, 0x5a);
    /// Campos y grupos de botones dentro de una página (filtro, vistas).
    pub const FIELD: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
    /// La opción elegida de un grupo de botones; una píldora activa.
    pub const TOGGLE_ON: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
    /// Etiquetas de formato de la barra de control («OGG», «320k») y botones planos.
    pub const CHIP: Color32 = Color32::from_rgb(0x38, 0x38, 0x38);
    pub const CHIP_TEXT: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);
    pub const SCROLL_TRACK: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
    pub const SCROLL_THUMB: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a);

    // --- Avance y volumen
    pub const SEEK_TRACK: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a);
    pub const SEEK_KNOB: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);
    pub const TIME: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);
    pub const TIME_TOTAL: Color32 = Color32::from_rgb(0x8c, 0x8c, 0x8c);

    // --- Barra lateral
    pub const NAV_TEXT: Color32 = Color32::from_rgb(0xcf, 0xcf, 0xcf);
    pub const NAV_PLAYLIST: Color32 = Color32::from_rgb(0xbd, 0xbd, 0xbd);

    // --- Panel de la cola
    pub const DOCK_TAB_OFF: Color32 = Color32::from_rgb(0x8c, 0x8c, 0x8c);
    pub const DOCK_TAB_ON: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
    pub const DOCK_SOURCE_BAR: Color32 = Color32::from_rgb(0x23, 0x23, 0x23);
    pub const DOCK_TEXT: Color32 = Color32::from_rgb(0xd6, 0xd6, 0xd6);
    pub const DOCK_SUB: Color32 = Color32::from_rgb(0x93, 0x93, 0x93);
    pub const DOCK_TIME: Color32 = Color32::from_rgb(0x8a, 0x8a, 0x8a);
    pub const DOCK_ALBUM: Color32 = Color32::from_rgb(0xa8, 0xa8, 0xa8);
    pub const DOCK_BUTTON: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);
    pub const DOCK_BUTTON_TEXT: Color32 = Color32::from_rgb(0xb4, 0xb4, 0xb4);
    /// The move buttons once a song you queued is selected: the button, hovered, its arrow.
    pub const DOCK_BUTTON_AWAKE: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x3c);
    pub const DOCK_BUTTON_AWAKE_HOVER: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a);
    pub const DOCK_BUTTON_TEXT_AWAKE: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
    pub const DOCK_FIELD: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
    /// A queue row's time on the selection band.
    pub const DOCK_TIME_SELECTED: Color32 = Color32::from_rgb(0xc9, 0xd6, 0xe8);

    // --- Artists
    /// The artist index column, and its filter field.
    pub const SURFACE_INDEX: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
    pub const INDEX_FIELD: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
    /// The type pills over Other releases: off and on, their labels and counts.
    pub const PILL: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
    pub const PILL_ON: Color32 = Color32::from_rgb(0x3d, 0x3d, 0x3d);
    pub const PILL_TEXT: Color32 = Color32::from_rgb(0xbd, 0xbd, 0xbd);
    pub const PILL_TEXT_ON: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
    /// Behind a release opened in place, its header and its songs.
    pub const RELEASE_OPEN: Color32 = Color32::from_rgb(0x21, 0x21, 0x21);
    /// The + that saves a release: its ring and its cross.
    pub const SAVE_RING: Color32 = Color32::from_rgb(0x6f, 0x6f, 0x6f);
    pub const SAVE_PLUS: Color32 = Color32::from_rgb(0xbd, 0xbd, 0xbd);
    /// Icons (chevron, +) on the selection band.
    pub const SELECTION_ICON: Color32 = Color32::from_rgb(0xc9, 0xd6, 0xe8);

    // --- Search
    /// The search dropdown's thin edge, and the shadow under it (four layers, outermost first).
    pub const POPUP_EDGE: Color32 = Color32::from_rgb(0x45, 0x45, 0x45);
    pub const POPUP_SHADOW: [Color32; 4] = [
        Color32::from_rgba_premultiplied(0, 0, 0, 26),
        Color32::from_rgba_premultiplied(0, 0, 0, 41),
        Color32::from_rgba_premultiplied(0, 0, 0, 56),
        Color32::from_rgba_premultiplied(0, 0, 0, 71),
    ];
    /// The line over See all results.
    pub const POPUP_LINE: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
    /// An album suggestion's record peeking out of its sleeve: the disc, its edge, its groove.
    pub const SLEEVE_DISC: Color32 = Color32::from_rgb(0x0d, 0x0d, 0x0d);
    pub const SLEEVE_EDGE: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
    pub const SLEEVE_GROOVE: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
    /// Text bars while results load (covers wait in `FIELD`).
    pub const PLACEHOLDER: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
    /// A result already in your library: the filled ring and its check.
    pub const SAVED_FILL: Color32 = Color32::from_rgb(0x3d, 0x3d, 0x3d);
    pub const SAVED_CHECK: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);

    // --- Settings
    /// A text field's edge (its face is `FIELD`).
    pub const FIELD_EDGE: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
    /// A dropdown's face (`MENU_HOVER` while it's open).
    pub const DROPDOWN: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
    /// A checkbox's box and its edge (the check is `TEXT`).
    pub const CHECKBOX: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
    pub const CHECKBOX_EDGE: Color32 = Color32::from_rgb(0x5a, 0x5a, 0x5a);
    /// A settings slider's filled part, gray: yellow stays with playback (its line is
    /// `SEEK_TRACK`, its knob `SEEK_KNOB`).
    pub const SLIDER_FILL: Color32 = Color32::from_rgb(0xa8, 0xa8, 0xa8);
    /// The disc behind the profile's initials.
    pub const AVATAR: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);

    // --- Notices
    /// A waiting spinner's ring (its turning part is `TEXT_SECONDARY`).
    pub const SPINNER_TRACK: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a);

    // --- Lyrics
    /// The line being sung (sung lines are `TEXT_TERTIARY`, coming ones `TEXT_SECONDARY`).
    pub const LYRIC_NOW: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
}

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub struct Palette {
    pub dark: bool,
    /// Fondo de la ventana (detrás de las tarjetas).
    pub bg: Color32,
    /// Tarjetas: contenido, barra del reproductor, paneles laterales.
    pub card: Color32,
    /// Elementos dentro de una tarjeta (filas, campos, chips).
    pub card2: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub faint: Color32,
    /// Ámbar de aviso suave (p. ej. una canción que suena por debajo de la calidad pedida).
    pub warn: Color32,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bg: Color32::from_rgb(6, 6, 6),
                card: Color32::from_rgb(20, 20, 20),
                card2: Color32::from_rgb(30, 30, 30),
                hover: Color32::from_rgb(38, 38, 38),
                border: Color32::from_rgb(36, 36, 36),
                text: Color32::from_rgb(242, 242, 242),
                weak: Color32::from_rgb(160, 160, 160),
                faint: Color32::from_rgb(100, 100, 100),
                warn: Color32::from_rgb(240, 170, 60),
            }
        } else {
            Self {
                dark,
                bg: Color32::from_rgb(238, 238, 240),
                card: Color32::WHITE,
                card2: Color32::from_rgb(244, 244, 246),
                hover: Color32::from_rgb(232, 232, 236),
                border: Color32::from_rgb(222, 222, 226),
                text: Color32::from_rgb(20, 20, 20),
                weak: Color32::from_rgb(105, 105, 110),
                faint: Color32::from_rgb(170, 170, 175),
                // Más oscuro: el ámbar claro apenas se lee sobre blanco.
                warn: Color32::from_rgb(176, 108, 0),
            }
        }
    }
}

pub fn palette(ctx: &egui::Context) -> Palette {
    Palette::new(ctx.theme() == egui::Theme::Dark)
}

/// Tinta sobre el panel de contenido de playlists y álbumes: en oscuro, blanco con transparencia,
/// que deja ver el degradado de la portada (como en la referencia de diseño).
#[derive(Clone, Copy)]
pub struct Ink {
    /// Títulos y nombres de canción.
    pub strong: Color32,
    /// Metadatos, columnas, números e iconos.
    pub dim: Color32,
    /// Separador bajo la cabecera de la tabla.
    pub line: Color32,
    /// Borde de los chips y su texto.
    pub chip: Color32,
    pub chip_text: Color32,
    /// Nombres de los artistas de la columna derecha.
    pub name: Color32,
    /// Fondo de una fila bajo el ratón o elegida.
    pub hover: Color32,
}

pub fn ink(p: &Palette) -> Ink {
    if p.dark {
        Ink {
            strong: Color32::from_white_alpha(225),
            dim: Color32::from_white_alpha(115),
            line: Color32::from_white_alpha(16),
            chip: Color32::from_white_alpha(29),
            chip_text: Color32::from_white_alpha(122),
            name: Color32::from_white_alpha(128),
            hover: Color32::from_white_alpha(10),
        }
    } else {
        Ink { strong: p.text, dim: p.weak, line: p.border, chip: p.border, chip_text: p.weak, name: p.text, hover: p.hover }
    }
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Seminegrita (Segoe UI Semibold): títulos de las tarjetas y textos de la barra de la biblioteca.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Semiligera (Segoe UI Semilight): el menú de los tres puntos del reproductor.
pub fn semilight(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semilight".into()))
}

/// Monospace for the Redirect URI and the Client ID: the system's (Consolas, Menlo, DejaVu Sans
/// Mono) when one loaded, egui's own otherwise.
pub fn mono(size: f32) -> FontId {
    if crate::fonts::MONO_LOADED.load(std::sync::atomic::Ordering::Relaxed) {
        FontId::new(size, FontFamily::Name("mono".into()))
    } else {
        FontId::monospace(size)
    }
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Aplica tema, escala y estilo visual.
pub fn apply(ctx: &egui::Context, theme: Theme, zoom: f32) {
    match theme {
        Theme::System => ctx.set_theme(egui::ThemePreference::System),
        Theme::Dark => ctx.set_theme(egui::ThemePreference::Dark),
        Theme::Light => ctx.set_theme(egui::ThemePreference::Light),
    }
    ctx.set_zoom_factor(zoom);
    for dark in [true, false] {
        let p = Palette::new(dark);
        let mut style = (*ctx.style_of(if dark { egui::Theme::Dark } else { egui::Theme::Light })).clone();
        let v = &mut style.visuals;
        *v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.override_text_color = Some(p.text);
        v.panel_fill = p.bg;
        // Menús y ventanas: gris uniforme, sin borde marcado.
        v.window_fill = p.card;
        v.extreme_bg_color = p.card2;
        v.faint_bg_color = p.card2;
        v.code_bg_color = p.card2;
        v.window_stroke = Stroke::new(1.0, p.border);
        v.window_corner_radius = CornerRadius::same(14);
        v.menu_corner_radius = CornerRadius::same(14);
        v.popup_shadow.color = Color32::from_black_alpha(if dark { 120 } else { 40 });
        v.window_shadow.color = Color32::from_black_alpha(if dark { 140 } else { 50 });
        v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        v.widgets.noninteractive.bg_fill = p.card;
        v.widgets.noninteractive.weak_bg_fill = p.card2;
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
        v.widgets.inactive.bg_fill = p.card2;
        v.widgets.inactive.weak_bg_fill = p.card2;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_fill = p.hover;
        v.widgets.hovered.weak_bg_fill = p.hover;
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.bg_fill = p.hover;
        v.widgets.active.weak_bg_fill = p.hover;
        v.widgets.active.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.active.bg_stroke = Stroke::NONE;
        v.widgets.open.bg_fill = p.hover;
        v.widgets.open.weak_bg_fill = p.hover;
        v.widgets.open.fg_stroke = Stroke::new(1.0, p.text);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(10);
            w.expansion = 0.0;
        }
        v.slider_trailing_fill = true;
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.menu_margin = egui::Margin::same(8);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size = egui::vec2(36.0, 24.0);
        style.spacing.slider_rail_height = 4.0;
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.floating = true;
        style.interaction.selectable_labels = false;
        style.text_styles.insert(egui::TextStyle::Body, regular(14.0));
        style.text_styles.insert(egui::TextStyle::Button, regular(14.0));
        style.text_styles.insert(egui::TextStyle::Small, regular(12.0));
        style.text_styles.insert(egui::TextStyle::Heading, bold(22.0));
        style.text_styles.insert(egui::TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace));
        ctx.set_style_of(if dark { egui::Theme::Dark } else { egui::Theme::Light }, style);
    }
}
