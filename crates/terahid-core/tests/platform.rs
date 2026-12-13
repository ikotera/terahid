use terahid_core::{
    Action, Context, Event, EventSource, InputAdapter, Key, Locale, Modifier, Origin, Phase, Text,
    Trigger,
};

struct Fake;
impl EventSource for Fake {
    type Error = std::convert::Infallible;
    fn next_event(&mut self) -> Result<Option<Event<'_>>, Self::Error> {
        Ok(Some(Event {
            trigger: &Trigger::Hotkey { key: Key::SPACE },
            context: Context {
                modifiers: Modifier::Cmd.into(),
                ..Context::default()
            },
            origin: Origin::Physical,
            phase: Phase::Press,
        }))
    }
}
impl InputAdapter for Fake {
    fn apply(&mut self, action: &Action) -> Result<(), Self::Error> {
        assert_eq!(*action, Action::Launcher);
        Ok(())
    }
}

#[test]
fn fake_adapter_runs_core_decision_without_an_os() {
    let config = terahid_core::Config::default();
    let engine = terahid_core::Engine::compile(&config).expect("既定値");
    let mut fake = Fake;
    let event = fake
        .next_event()
        .expect("疑似入力成功")
        .expect("1 イベント");
    let terahid_core::Decision::Apply(action) = engine.evaluate(&event) else {
        panic!("疑似入力に対応する動作が必要")
    };
    assert!(fake.apply(action).is_ok());
}

#[test]
fn english_settings_labels_are_in_one_dictionary() {
    assert_eq!(Locale::English.text(Text::Settings), "Settings");
    assert_eq!(
        Locale::English.text(Text::ScrollingPointer),
        "Scrolling & Pointer"
    );
}
