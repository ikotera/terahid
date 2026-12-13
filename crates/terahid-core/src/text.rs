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
    StatusActive,
    StatusPaused,
    StatusPassThrough,
    BypassEmergency,
    BypassSlowCallbacks,
    BypassTapDisabled,
    InputHooksOff,
    InputHooksFailed,
    PermissionInputMonitoring,
    PermissionAccessibility,
    Granted,
    NotGranted,
    OpenInputMonitoringSettings,
    OpenAccessibilitySettings,
    ReloadConfig,
    ConfigKept,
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
        Text::StatusActive => "Active",
        Text::StatusPaused => "Paused",
        Text::StatusPassThrough => "Pass-Through",
        Text::BypassEmergency => "Emergency stop",
        Text::BypassSlowCallbacks => "Callbacks too slow",
        Text::BypassTapDisabled => "Event tap disabled repeatedly",
        Text::InputHooksOff => "Input hooks are off",
        Text::InputHooksFailed => "Input hooks could not start",
        Text::PermissionInputMonitoring => "Input Monitoring",
        Text::PermissionAccessibility => "Accessibility",
        Text::Granted => "Granted",
        Text::NotGranted => "Not Granted",
        Text::OpenInputMonitoringSettings => "Open Input Monitoring Settings…",
        Text::OpenAccessibilitySettings => "Open Accessibility Settings…",
        Text::ReloadConfig => "Reload Configuration",
        Text::ConfigKept => "Using last valid configuration",
    }
}
