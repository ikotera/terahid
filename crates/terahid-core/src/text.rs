/// 表示文言の識別子。画面は文字列でなくこの型を参照する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    AppName,
    Settings,
    Keyboard,
    MouseButtons,
    Gestures,
    ScrollingPointer,
    Permissions,
    General,
    Pause,
    Resume,
    OpenConfig,
    Quit,
    LauncherPlaceholder,
    PermissionRequired,
    InvalidConfiguration,
    EmergencyStop,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    English,
}
impl Locale {
    pub fn text(self, text: Text) -> &'static str {
        match self {
            Self::English => english(text),
        }
    }
}
fn english(text: Text) -> &'static str {
    match text {
        Text::AppName => "terahid",
        Text::Settings => "Settings",
        Text::Keyboard => "Keyboard",
        Text::MouseButtons => "Mouse Buttons",
        Text::Gestures => "Gestures",
        Text::ScrollingPointer => "Scrolling & Pointer",
        Text::Permissions => "Permissions",
        Text::General => "General",
        Text::Pause => "Pause",
        Text::Resume => "Resume",
        Text::OpenConfig => "Open Configuration File",
        Text::Quit => "Quit terahid",
        Text::LauncherPlaceholder => "Search Applications",
        Text::PermissionRequired => "Permission Required",
        Text::InvalidConfiguration => "Invalid Configuration",
        Text::EmergencyStop => "Emergency Stop",
    }
}
