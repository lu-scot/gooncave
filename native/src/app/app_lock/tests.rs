use super::*;

struct Platform {
    jobs: std::sync::mpsc::Receiver<(u64, Job)>,
    results: std::sync::mpsc::Sender<ResultMessage>,
}

fn controller() -> (Controller, Platform) {
    let (requests, jobs) = std::sync::mpsc::channel();
    let (results, replies) = std::sync::mpsc::channel();
    let controller = Controller {
        bridge: Some(Bridge {
            requests,
            results: replies,
        }),
        ..Controller::default()
    };
    (controller, Platform { jobs, results })
}

fn answer(code: bool, locked: bool) -> Result<Answer, String> {
    Ok(Answer {
        state: State {
            code,
            face: false,
            biometry: "none".into(),
            wait: 0,
            locked,
        },
        message: None,
    })
}

fn enter(controller: &mut Controller, digits: &str) {
    for digit in digits.chars() {
        controller.input(Input::Digit(digit));
    }
    controller.input(Input::Submit);
}

#[test]
fn blocks_the_library_until_the_current_state_is_known() {
    let (mut controller, platform) = controller();
    assert!(controller.gate());
    controller.send(Job::State, true);
    let (first, _) = platform.jobs.try_recv().unwrap();

    controller.send(Job::State, true);
    let (current, _) = platform.jobs.try_recv().unwrap();
    platform
        .results
        .send((first, answer(false, false)))
        .unwrap();
    assert!(!controller.collect());
    assert!(controller.gate());

    platform
        .results
        .send((current, Err("keystore unavailable".into())))
        .unwrap();
    assert!(controller.collect());
    assert!(controller.gate());
    assert!(controller.view().unwrap().retry);

    controller.input(Input::Retry);
    let (retry, job) = platform.jobs.try_recv().unwrap();
    assert!(matches!(job, Job::State));
    platform
        .results
        .send((retry, answer(false, false)))
        .unwrap();
    assert!(controller.collect());
    assert!(!controller.gate());
}

#[test]
fn validates_pin_length_and_confirmation_before_saving() {
    let (mut controller, platform) = controller();
    controller.state = Some(answer(false, false).unwrap().state);
    controller.toggle(Setting::Code);

    enter(&mut controller, "123");
    assert!(matches!(controller.sheet, Some(Sheet::Choose)));
    controller.input(Input::Delete);
    assert_eq!(controller.view().unwrap().dots, 2);
    controller.input(Input::Cancel);

    controller.toggle(Setting::Code);
    enter(&mut controller, "1234567890129");
    assert!(matches!(&controller.sheet, Some(Sheet::Confirm(code)) if code == "123456789012"));
    enter(&mut controller, "1234");
    assert!(matches!(controller.sheet, Some(Sheet::Choose)));
    assert!(controller.view().unwrap().error);
    assert!(platform.jobs.try_recv().is_err());

    enter(&mut controller, "5678");
    enter(&mut controller, "5678");
    let (id, job) = platform.jobs.try_recv().unwrap();
    assert!(matches!(job, Job::EnableCode { code, confirm_face: false } if code == "5678"));
    platform.results.send((id, answer(true, false))).unwrap();
    assert!(controller.collect());
    assert!(controller.view().is_none());
    assert!(controller.state.unwrap().options().code);
}

#[test]
fn only_successful_platform_authentication_reveals_the_library() {
    let (mut controller, platform) = controller();
    controller.state = Some(answer(true, true).unwrap().state);

    enter(&mut controller, "1234");
    let (id, job) = platform.jobs.try_recv().unwrap();
    assert!(matches!(job, Job::Authenticate { code: Some(code), change: None } if code == "1234"));
    let mut wrong = answer(true, true).unwrap();
    wrong.message = Some("Wrong code.");
    wrong.state.wait = 60;
    platform.results.send((id, Ok(wrong))).unwrap();
    assert!(controller.collect());
    assert!(controller.gate());
    assert!(!controller.view().unwrap().can_submit);
    enter(&mut controller, "5678");
    assert!(platform.jobs.try_recv().is_err());
    assert_eq!(controller.view().unwrap().dots, 0);

    controller.cooldown = None;
    enter(&mut controller, "5678");
    let (id, job) = platform.jobs.try_recv().unwrap();
    assert!(matches!(job, Job::Authenticate { code: Some(code), change: None } if code == "5678"));
    platform.results.send((id, answer(true, false))).unwrap();
    assert!(controller.collect());
    assert!(!controller.gate());
}
