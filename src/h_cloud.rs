use clap::{Parser, Subcommand};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const SUPABASE_URL: &str = "https://supabase.co";
const ANON_KEY: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJpc3MiOiJzdXBhYmFzZSIsInJlZiI6InBhZHBqbnVrd2NkaWhpc3ZocWl4Iiwicm9sZSI6ImFub24iLCJpYXQiOjE3OTY5OTc0NzUsImV4cCI6MjExMjU3MzQ3NX0.2Zl1fk4IsgG-2ksAlnL0fmWQPObSMVII6o_PN6hE0KM";
const PORTAL_LINK: &str = "https://surge.sh";

#[derive(Parser)]
#[command(name = "h-cloud", version = "3.1.1", about = "Heat-Cloud CLI & Service Access Gateway")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Generate an access code & live tunnel link for Heat-Cloud services
    Access {
        #[arg(long, default_value = "3000")]
        port: u16,
    },
    /// List available Heat-Cloud hosted services
    Services,
}

fn generate_code() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let num = (nanos % 9_000_000_000_000_000) + 1_000_000_000_000_000;
    num.to_string()
}

fn sync_supabase(code: &str, tunnel_url: Option<&str>) {
    let url_json = match tunnel_url {
        Some(u) => format!("\"{}\"", u),
        None => "null".to_string(),
    };
    let payload = format!(
        "{{\"session_key\":\"{}\",\"tunnel_url\":{},\"status\":\"active\"}}",
        code, url_json
    );
    let _ = Command::new("curl")
        .args([
            "-s", "-X", "POST", SUPABASE_URL,
            "-H", &format!("apikey: {}", ANON_KEY),
            "-H", &format!("Authorization: Bearer {}", ANON_KEY),
            "-H", "Content-Type: application/json",
            "-H", "Prefer: resolution=merge-duplicates",
            "-d", &payload,
        ])
        .output();
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Services => {
            println!("\n=== HEAT-CLOUD SERVICE CATALOG (200+ Stack Ready) ===");
            println!("  [Runtime]   heat-dev (:3000), heat-api (:4000), polyglot-go-java-c, loop");
            println!("  [Registry]  cargo-oci, verdaccio-npm, athens-go, maven-nexus");
            println!("  [Data]      postgres, redis, minio-s3, qdrant-vector, meilisearch");
            println!("  [DevOps]    gitea, woodpecker-ci, vaultwarden, uptime-kuma, code-server");
            println!("  [AI/Media]  ollama-llm, open-webui, whisper, jellyfin, immich\n");
            println!("Run `h-cloud access --port 3000` to generate an access code & link.\n");
        }
        Commands::Access { port } => {
            let code = generate_code();
            let formatted_code = format!(
                "{}-{}-{}-{}",
                &code[0..4], &code[4..8], &code[8..12], &code[12..16]
            );
            sync_supabase(&code, None);

            println!("\n==================================================");
            println!("  HEAT-CLOUD ACCESS GRANTED");
            println!("==================================================");
            println!("  Access Code : {}", formatted_code);
            println!("  Raw Key     : {}", code);
            println!("  Portal Link : {}", PORTAL_LINK);
            println!("  Target Port : http://localhost:{}", port);
            println!("==================================================");
            println!("  Starting Cloudflare Tunnel (Ctrl+C to close)...\n");

            let target = format!("http://localhost:{}", port);
            let mut child = match Command::new("cloudflared")
                .args(["tunnel", "--url", &target])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(_) => {
                    println!("  [!] cloudflared not found in PATH. Use Portal Link + Access Code above.");
                    return;
                }
            };

            if let Some(stderr) = child.stderr.take() {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(idx) = line.find("https://") {
                        let url_part = &line[idx..];
                        if let Some(end) = url_part.find("trycloudflare.com") {
                            let public_url = &url_part[..end + "trycloudflare.com".len()];
                            sync_supabase(&code, Some(public_url));
                            println!("  Live Direct Link : {}", public_url);
                            println!("  Synced to Portal : {} (Code: {})\n", PORTAL_LINK, formatted_code);
                        }
                    }
                }
            }
            let _ = child.wait();
        }
    }
}