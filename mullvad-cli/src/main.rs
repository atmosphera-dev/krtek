use anyhow::Result;
use clap::Parser;
#[cfg(all(unix, not(target_os = "android")))]
use clap::ValueEnum;
#[cfg(unix)]
use nix::sys::signal::SigHandler;

mod cmds;
mod format;
#[cfg(target_os = "linux")]
mod network_manager;
#[cfg(target_os = "linux")]
mod service;
use cmds::*;

use crate::cmds::{reset::SettingsKey, split_tunnel::shared::SplitTunnel};

/// Name the command is installed as. The cargo binary keeps its upstream name.
pub const BIN_NAME: &str = "krtek";

/// Shell with auto-generated completion script available.
///
/// NOTE: this enum as a copy of [`clap_complete::Shell`],
/// with Nushell added.
#[cfg(all(unix, not(target_os = "android")))]
#[derive(Clone, ValueEnum, Debug)]
enum CompletionShell {
    /// Bourne Again `SHell` (bash)
    Bash,
    /// Elvish shell
    Elvish,
    /// Friendly Interactive `SHell` (fish)
    Fish,
    /// `PowerShell`
    #[value(name = "powershell")]
    PowerShell,
    /// Z `SHell` (zsh)
    Zsh,
    /// Nushell
    Nushell,
}

#[cfg(all(unix, not(target_os = "android")))]
impl CompletionShell {
    fn generate_to(self, dir: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
        use clap::CommandFactory;
        use clap_complete::Shell;

        let mut command = Cli::command();
        match self {
            Self::Bash => clap_complete::generate_to(Shell::Bash, &mut command, BIN_NAME, dir),
            Self::Elvish => clap_complete::generate_to(Shell::Elvish, &mut command, BIN_NAME, dir),
            Self::Fish => clap_complete::generate_to(Shell::Fish, &mut command, BIN_NAME, dir),
            Self::Nushell => clap_complete::generate_to(
                clap_complete_nushell::Nushell,
                &mut command,
                BIN_NAME,
                dir,
            ),
            Self::PowerShell => {
                clap_complete::generate_to(Shell::PowerShell, &mut command, BIN_NAME, dir)
            }
            Self::Zsh => clap_complete::generate_to(Shell::Zsh, &mut command, BIN_NAME, dir),
        }
    }
}

#[derive(Debug, Parser)]
#[command(name = BIN_NAME, version = mullvad_version::VERSION, about, long_about = None)]
#[command(propagate_version = true)]
enum Cli {
    /// Control and display information about your Mullvad account
    #[clap(subcommand)]
    Account(account::Account),

    /// Control the daemon auto-connect setting
    #[clap(subcommand)]
    AutoConnect(auto_connect::AutoConnect),

    /// Receive notifications about beta updates
    #[clap(subcommand)]
    BetaProgram(beta_program::BetaProgram),

    /// Control whether to block network access when disconnected from VPN
    #[clap(subcommand)]
    LockdownMode(lockdown::LockdownMode),

    /// Debug commands used for internal testing of the app.
    ///
    /// These commands will likely set the app in an invalid state, which is
    /// used to test security under various edge cases.
    #[clap(subcommand, hide = true)]
    Debug(debug::DebugCommands),

    /// Configure DNS servers to use when connected
    #[clap(subcommand)]
    Dns(dns::Dns),

    /// Control the allow local network sharing setting
    #[clap(subcommand)]
    Lan(lan::Lan),

    /// Connect to a VPN relay
    Connect {
        /// Wait until connected before exiting
        #[arg(long, short = 'w')]
        wait: bool,
    },

    /// Disconnect from the VPN
    Disconnect {
        /// Wait until disconnected before exiting
        #[arg(long, short = 'w')]
        wait: bool,
    },

    /// Reconnect to any matching VPN relay
    Reconnect {
        /// Wait until connected before exiting
        #[arg(long, short = 'w')]
        wait: bool,
    },

    /// Manage relay and tunnel constraints
    #[clap(subcommand)]
    Relay(relay::Relay),
    /// Manage Mullvad API access methods.
    ///
    /// Access methods are used to connect to the Mullvad API via one of
    /// Mullvad's bridge servers or a custom proxy (SOCKS5 & Shadowsocks) when
    /// and where establishing a direct connection does not work.
    ///
    /// If the Krtek daemon is unable to connect to the Mullvad API, it will
    /// automatically try to use any other configured access method and re-try
    /// the API call. If it succeeds, all subsequent API calls are made using
    /// the new access method. Otherwise it will re-try using yet another access
    /// method.
    ///
    /// The Mullvad API is used for logging in, accessing the relay list,
    /// rotating Wireguard keys and more.
    #[clap(subcommand)]
    ApiAccess(api_access::ApiAccess),

    /// Manage use of anti censorship methods for WireGuard.
    /// Can make WireGuard traffic look like something else on the network.
    /// Helps circumvent censorship and to establish a tunnel when on restricted networks
    #[clap(subcommand)]
    AntiCensorship(anti_censorship::AntiCensorship),

    #[clap(subcommand)]
    SplitTunnel(SplitTunnel),

    /// Return the state of the VPN tunnel
    Status {
        #[clap(subcommand)]
        cmd: Option<status::Status>,

        #[clap(flatten)]
        args: status::StatusArgs,
    },

    /// Manage tunnel options
    #[clap(subcommand)]
    Tunnel(tunnel::Tunnel),

    /// Manage your own WireGuard tunnel, for example to your home.
    ///
    /// It works beside Mullvad and without a Mullvad account.
    #[clap(subcommand)]
    Wireguard(wireguard::Wireguard),

    /// Manage rules for devices on your local networks, which are reached directly.
    #[clap(subcommand)]
    LocalNetwork(local_network::LocalNetwork),

    /// Look up your own domains only at your own DNS server.
    ///
    /// They are never looked up anywhere else, also when that server can't be reached.
    #[clap(subcommand)]
    SplitDns(split_dns::SplitDns),

    /// Send pings and show which way they take
    Ping {
        /// IP address or hostname
        host: String,

        /// How many to send
        #[arg(long, short = 'c', default_value_t = 4)]
        count: u32,
    },

    /// Look up a domain and show which DNS server answers, and which way the question takes
    DnsCheck {
        /// For example nas.home.example
        domain: String,
    },

    /// Show information about the current Krtek version
    /// and available versions
    Version,

    /// Generate completion scripts for the specified shell
    #[cfg(all(unix, not(target_os = "android")))]
    #[command(hide = true)]
    ShellCompletions {
        /// The shell to generate the script for
        shell: CompletionShell,

        /// Output directory where the shell completions are written
        #[arg(default_value = "./")]
        dir: std::path::PathBuf,
    },

    /// Reset settings, caches, and logs
    FactoryReset {
        #[clap(long, short = 'y', default_value_t = false)]
        assume_yes: bool,
    },

    /// Reset settings only, but remain logged in and keep logs and caches
    ResetSettings {
        #[clap(long, short = 'y', default_value_t = false)]
        assume_yes: bool,

        #[arg(long, short = 'p', num_args = 0..)]
        preserve: Vec<SettingsKey>,
    },

    /// Manage custom lists
    #[clap(subcommand)]
    CustomList(custom_list::CustomList),

    /// Apply a JSON patch generated by 'export-settings'
    #[clap(arg_required_else_help = true)]
    ImportSettings {
        /// File to read from. If this is "-", read from standard input
        file: String,
    },

    /// Export a JSON patch based on the current settings
    #[clap(arg_required_else_help = true)]
    ExportSettings {
        /// File to write to. If this is "-", write to standard output
        file: String,
    },

    /// Manage logs and tracing
    #[clap(subcommand)]
    Log(log::Log),

    /// Show and switch Krtek in the menus of NetworkManager. Only its service runs this
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    NetworkManager,
}

#[tokio::main]
async fn main() -> Result<()> {
    // Handle SIGPIPE
    // https://stackoverflow.com/questions/65755853/simple-word-count-rust-program-outputs-valid-stdout-but-panicks-when-piped-to-he/65760807
    // https://github.com/typst/typst/pull/5444
    #[cfg(unix)]
    set_sigpipe(SigHandler::SigDfl).unwrap();

    let command = Cli::parse();
    #[cfg(unix)]
    if notices_a_closed_pipe(&command) {
        set_sigpipe(SigHandler::SigIgn).unwrap();
    }
    #[cfg(target_os = "linux")]
    let is_watched = is_watched(&command);
    let command = run(command);
    #[cfg(target_os = "linux")]
    let result = tokio::select! {
        result = command => result.map_err(service::explain),
        hanging = service::hangs(), if is_watched => {
            // Returning would wait for a question to the user that is still open.
            eprintln!("Error: {hanging}");
            std::process::exit(1);
        }
    };
    #[cfg(not(target_os = "linux"))]
    let result = command.await;
    result
}

/// Whether a service that doesn't answer ends the command.
#[cfg(target_os = "linux")]
fn is_watched(command: &Cli) -> bool {
    match command {
        // Trying a way to Mullvad's servers keeps the service busy for longer than any other command.
        Cli::ApiAccess(_) => false,
        // It goes on when the service is back.
        Cli::NetworkManager => false,
        // It says so itself.
        Cli::Status { cmd, .. } => !matches!(cmd, Some(status::Status::Connections { .. })),
        _ => true,
    }
}

async fn run(command: Cli) -> Result<()> {
    match command {
        Cli::Account(cmd) => cmd.handle().await,
        Cli::Connect { wait } => tunnel_state::connect(wait).await,
        Cli::Reconnect { wait } => tunnel_state::reconnect(wait).await,
        Cli::Debug(cmd) => cmd.handle().await,
        Cli::Disconnect { wait } => tunnel_state::disconnect(wait).await,
        Cli::AutoConnect(cmd) => cmd.handle().await,
        Cli::BetaProgram(cmd) => cmd.handle().await,
        Cli::LockdownMode(cmd) => cmd.handle().await,
        Cli::Dns(cmd) => cmd.handle().await,
        Cli::Lan(cmd) => cmd.handle().await,
        Cli::AntiCensorship(cmd) => cmd.handle().await,
        Cli::ApiAccess(cmd) => cmd.handle().await,
        Cli::Version => version::print().await,
        Cli::FactoryReset { assume_yes } => reset::handle_factory_reset(assume_yes).await,
        Cli::ResetSettings {
            assume_yes,
            preserve,
        } => reset::handle_settings_reset(assume_yes, preserve).await,
        Cli::Relay(cmd) => cmd.handle().await,
        Cli::Tunnel(cmd) => cmd.handle().await,
        Cli::Wireguard(cmd) => cmd.handle().await,
        Cli::LocalNetwork(cmd) => cmd.handle().await,
        Cli::SplitDns(cmd) => cmd.handle().await,
        Cli::Ping { host, count } => tools::ping(host, count).await,
        Cli::DnsCheck { domain } => tools::dns_check(domain).await,
        Cli::SplitTunnel(cmd) => cmd.handle().await,
        Cli::Status { cmd, args } => status::handle(cmd, args).await,
        Cli::CustomList(cmd) => cmd.handle().await,
        Cli::ImportSettings { file } => patch::import(file).await,
        Cli::ExportSettings { file } => patch::export(file).await,
        Cli::Log(cmd) => cmd.handle().await,
        #[cfg(target_os = "linux")]
        Cli::NetworkManager => network_manager::run().await,

        #[cfg(all(unix, not(target_os = "android")))]
        Cli::ShellCompletions { shell, dir } => {
            use anyhow::Context;
            // FIXME: The shell completions include hidden commands (including "shell-completions")
            println!("Generating shell completions to {}", dir.display());
            shell
                .generate_to(&dir)
                .context("Failed to generate shell completions")?;
            Ok(())
        }
    }
}

/// Whether the command ends in order by itself when nobody reads its output any more. The signal would
/// end it before that, with another code.
#[cfg(unix)]
fn notices_a_closed_pipe(command: &Cli) -> bool {
    // A connection that the other side closes is no reason to end either.
    #[cfg(target_os = "linux")]
    if matches!(command, Cli::NetworkManager) {
        return true;
    }
    matches!(
        command,
        Cli::Status {
            cmd: Some(status::Status::Connections { .. }),
            ..
        }
    )
}

/// Every command but two uses the default signal handler for `SIGPIPE`.
///
/// By default, Rust replaces it with an empty handler because reasons: <https://github.com/rust-lang/rust/issues/119980>
#[cfg(unix)]
fn set_sigpipe(handler: SigHandler) -> Result<(), nix::errno::Errno> {
    use nix::sys::signal::{Signal, signal};
    // SAFETY: We do not use the previous signal handler, which could cause UB if done carelessly:
    // https://pubs.opengroup.org/onlinepubs/9699919799/functions/signal.html
    unsafe { signal(Signal::SIGPIPE, handler) }?;
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn two_commands_go_on_after_a_closed_pipe() {
        for (command, expected) in [
            ("krtek status", false),
            ("krtek status --json listen", false),
            ("krtek status --json connections", true),
            ("krtek status --json connections --listen", true),
            ("krtek network-manager", true),
            ("krtek relay list", false),
        ] {
            let parsed = Cli::try_parse_from(command.split(' ')).unwrap();
            assert_eq!(notices_a_closed_pipe(&parsed), expected, "{command}");
        }
    }

    #[test]
    fn a_service_that_hangs_ends_every_command_but_three() {
        for (command, expected) in [
            ("krtek status", true),
            ("krtek status --json listen", true),
            ("krtek wireguard status", true),
            ("krtek status --json connections", false),
            ("krtek status --json connections --listen", false),
            ("krtek api-access get", false),
            ("krtek network-manager", false),
        ] {
            let parsed = Cli::try_parse_from(command.split(' ')).unwrap();
            assert_eq!(is_watched(&parsed), expected, "{command}");
        }
    }
}
