#[cfg(unix)]
#[test]
fn accepting_interactive_configuration_preserves_existing_preferences() {
    use promptfm::{
        config::{Config, Frequency, Music, Paths, Recommendations},
        providers::Provider,
    };
    use std::process::Command;

    let directory = tempfile::TempDir::new().unwrap();
    let paths = Paths::discover(Some(directory.path().to_path_buf())).unwrap();
    let configuration = Config {
        music: Music {
            provider: Provider::AppleMusic,
            favorite_genres: vec!["jazz".into()],
            ..Music::default()
        },
        recommendations: Recommendations {
            frequency: Frequency::Rare,
            cooldown_minutes: 45,
            ..Recommendations::default()
        },
        ..Config::default()
    };
    configuration.save(&paths).unwrap();
    let output = Command::new("python3")
        .arg("-c")
        .arg(
            r#"import errno, os, pty, select, signal, sys, time
pid, terminal = pty.fork()
if pid == 0:
    os.environ['TERM'] = 'xterm'
    os.execv(sys.argv[1], [sys.argv[1], '--state-dir', sys.argv[2], 'config'])
prompts = [b'Choose your music platform', b'What should happen when music is recommended?', b'How frequently?', b'Favorite genres, comma-separated (optional)']
transcript = b''
position = 0
deadline = time.monotonic() + 10
status = None
while time.monotonic() < deadline:
    ready, _, _ = select.select([terminal], [], [], 0.1)
    if ready:
        try:
            chunk = os.read(terminal, 65536)
        except OSError as error:
            if error.errno != errno.EIO:
                raise
            chunk = b''
        transcript += chunk
        if position < len(prompts) and prompts[position] in transcript:
            os.write(terminal, b'\r')
            position += 1
            transcript = b''
    ended, result = os.waitpid(pid, os.WNOHANG)
    if ended:
        status = result
        break
if status is None:
    os.kill(pid, signal.SIGKILL)
    os.waitpid(pid, 0)
    raise AssertionError('Interactive configuration did not complete: ' + repr(transcript))
assert os.waitstatus_to_exitcode(status) == 0, repr(transcript)
assert position == len(prompts), position
"#,
        )
        .arg(env!("CARGO_BIN_EXE_promptfm"))
        .arg(directory.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let configured = Config::load(&paths).unwrap();
    assert_eq!(
        configured.music.provider,
        Provider::AppleMusic,
        "Accepting the interactive defaults must preserve the existing music provider"
    );
    assert_eq!(configured.recommendations.frequency, Frequency::Rare);
    assert_eq!(configured.music.favorite_genres, ["jazz"]);
}
