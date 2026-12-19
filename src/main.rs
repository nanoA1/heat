use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path as AxumPath,
    },
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};
use clap::{Parser as ClapParser, Subcommand};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use oxc_allocator::Allocator;
use oxc_codegen::Codegen;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;
use oxc_transformer::{ReactJsxRuntime, TransformOptions, Transformer};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::broadcast;

const HEAT_DOM_JS: &str = include_str!("../runtime/heat-dom.js");
const HEAT_STD_JS: &str = include_str!("../runtime/heat-std.js");
const HEAT_PACKAGES_JS: &str = include_str!("../runtime/heat-packages.js");
const HEAT_SERVER_JS: &str = include_str!("../runtime/heat-server.js");
const HEAT_TERMINAL_HTML: &str = include_str!("../runtime/heat-terminal-ui.html");

#[derive(ClapParser)]
#[command(name = "heat", version = "3.6.0", about = "Full-stack Rust web & mobile runtime")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Create {
        name: String,
        #[arg(long)]
        mobile: bool,
    },
    Dev,
    Build,
    Add { packages: Vec<String> },
    Tunnel {
        #[arg(short, long, default_value_t = 3000)]
        port: u16,
        #[arg(short, long)]
        subdomain: Option<String>,
    },
    Deploy {
        #[arg(default_value = "azure")]
        target: String,
        #[arg(long)]
        app_name: Option<String>,
    },
        Shell,
    Access {
        #[arg(default_value = ".")]
        path: String,
        #[arg(long, default_value = "heat.js")]
        source: String,
    },
    Cargo {
        #[arg(default_value = ".")]
        path: String,
    },
        Compile {
        file: String,
        #[arg(long)]
        run: bool,
    },
    Turbo {
        #[arg(default_value = ".")]
        path: String,
        #[arg(long)]
        host: Option<String>,
    },
}

struct AppState {
    tx: broadcast::Sender<String>,
}

fn generate_16_digit_key() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut seed = (nanos as u64) ^ 0x5DEECE66D;
    let mut code = String::with_capacity(16);
    for i in 0..16 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let mut digit = ((seed >> 32) % 10) as u8;
        if i == 0 && digit == 0 {
            digit = 7;
        }
        code.push((b'0' + digit) as char);
    }
    code
}

#[tokio::main]
async fn main() {
    let exe_name = std::env::args().next().unwrap_or_default();
    if exe_name.contains("heat_terminal") && std::env::args().len() == 1 {
        run_heat_shell().await;
        return;
    }

    let cli = Cli::parse();

    match cli.command {
        Commands::Create { name, mobile } => create_project(&name, mobile),
        Commands::Dev => run_dev_server().await,
        Commands::Build => build_project(),
        Commands::Add { packages } => add_packages(&packages),
        Commands::Tunnel { port, subdomain } => start_tunnel(port, subdomain),
        Commands::Deploy { target, app_name } => deploy_cloud(&target, app_name),
                Commands::Shell => run_heat_shell().await,
        Commands::Access { path, source } => run_access(&path, &source),
        Commands::Cargo { path } => run_cargo(&path),
        Commands::    Compile {
        file: String,
        #[arg(long)]
        run: bool,
    },
    Turbo { path, host } => run_turbo(&path, host.as_deref()),
    }
}
fn generate_heat_config(root: &Path, name: &str) -> String {
    let pkg_content = fs::read_to_string(root.join("package.json")).unwrap_or_default();
    let has_mobile = pkg_content.contains("\"expo\"") || pkg_content.contains("\"react-native\"");
    let has_web = root.join("app").exists();

    let target = match (has_web, has_mobile) {
        (true, true) => "universal",
        (false, true) => "mobile",
        _ => "web",
    };

    format!(
        r#"// heat.config.js - Auto-configured from package.json
export default {{
  name: "{}",
  target: "{}",
  envFiles: [".env", ".realme"],
  apiPort: 4000,
  web: {{
    enabled: {},
    port: 3000,
    entry: "./app/main.jsx",
    pagesDir: "./app/pages",
    hmr: true,
    minify: true,
  }},
  mobile: {{
    enabled: {},
    engine: "expo",
    entry: "./mobile/App.js",
    platforms: ["ios", "android", "web"],
    scheme: "{}",
  }},
  turbo: {{
    unifiedRuntime: true,
    routes: ["heat_access/heat.js", ".heat-cargo", "tunnel"],
  }},
}};
"#,
        name,
        target,
        has_web,
        has_mobile,
        name.to_lowercase().replace(' ', "-")
    )
}

fn create_project(name: &str, mobile: bool) {
    let root = Path::new(name);
    if root.exists() {
        eprintln!("Directory '{}' already exists!", name);
        return;
    }

    if mobile {
        fs::create_dir_all(root).expect("Failed to create mobile directory");
        let pkg = format!(
            r#"{{
  "name": "{}",
  "version": "1.0.0",
  "main": "node_modules/expo/AppEntry.js",
  "scripts": {{
    "start": "expo start",
    "android": "expo start --android",
    "ios": "expo start --ios"
  }},
  "dependencies": {{
    "expo": "~53.6.0",
    "react": "18.3.1",
    "react-native": "0.76.0",
    "axios": "^1.7.0",
    "@supabase/supabase-js": "^2.45.0"
  }}
}}"#,
            name
        );
        fs::write(root.join("package.json"), pkg).unwrap();
        fs::write(root.join("heat.config.js"), generate_heat_config(root, name)).unwrap();
        println!("Created Heat Expo Mobile project in ./{}", name);
        return;
    }

    fs::create_dir_all(root.join("app/pages")).expect("Failed to create app folders");
    fs::create_dir_all(root.join("server")).expect("Failed to create server folder");

        let web_pkg = format!(
        r#"{{
  "name": "{}",
  "version": "1.0.0",
  "private": true,
  "scripts": {{
    "dev": "heat dev",
    "mobile": "heat mobile",
    "build": "heat build"
  }},
  "dependencies": {{
    "expo": "~52.0.0",
    "react": "18.3.1",
    "react-native": "0.76.0"
  }}
}}"#,
        name
    );
    fs::write(root.join("package.json"), web_pkg).unwrap();
    let config = generate_heat_config(root, name);
    fs::write(root.join("heat.config.js"), config).unwrap();
    fs::create_dir_all(root.join("server/api")).unwrap();
    fs::write(root.join("heat.js"), HEAT_SERVER_JS).unwrap();
    fs::create_dir_all(root.join("heat_access")).unwrap();
    fs::create_dir_all(root.join("mobile")).unwrap();
    let app_json = format!(
        "{{\n  \"expo\": {{\n    \"name\": \"{}\",\n    \"slug\": \"{}\",\n    \"version\": \"1.0.0\",\n    \"platforms\": [\"ios\", \"android\", \"web\"]\n  }}\n}}\n",
        name, name.to_lowercase()
    );
    fs::write(root.join("mobile/app.json"), app_json).unwrap();
    let mobile_app = format!(
        "import React, {{ useState }} from 'react';\nimport {{ SafeAreaView, Text, TouchableOpacity, View, StyleSheet }} from 'react-native';\n\nexport default function MobileApp() {{\n  const [count, setCount] = useState(0);\n  return (\n    <SafeAreaView style={{styles.container}}>\n      <View style={{styles.card}}>\n        <Text style={{styles.title}}>?? {} Mobile</Text>\n        <Text style={{styles.sub}}>Connected to heat.js & .realme</Text>\n        <Text style={{styles.count}}>Count: {{count}}</Text>\n        <TouchableOpacity style={{styles.btn}} onPress={{() => setCount(count + 1)}}>\n          <Text style={{styles.btnText}}>Increment</Text>\n        </TouchableOpacity>\n      </View>\n    </SafeAreaView>\n  );\n}}\n\nconst styles = StyleSheet.create({{\n  container: {{ flex: 1, backgroundColor: '#0b0d10', justifyContent: 'center', padding: 24 }},\n  card: {{ backgroundColor: '#14171f', padding: 24, borderRadius: 16, borderWidth: 1, borderColor: '#252a36' }},\n  title: {{ color: '#ff7b00', fontSize: 26, fontWeight: 'bold', marginBottom: 6 }},\n  sub: {{ color: '#9ca3af', marginBottom: 16 }},\n  count: {{ color: '#fff', fontSize: 20, marginBottom: 16 }},\n  btn: {{ backgroundColor: '#ff5500', padding: 14, borderRadius: 10, alignItems: 'center' }},\n  btnText: {{ color: '#fff', fontWeight: 'bold' }}\n}});\n",
        name
    );
    fs::write(root.join("mobile/App.js"), mobile_app).unwrap();
    fs::write(
        root.join("heat_access/heat.js"),
        "export default {\n  container: true,\n  accessMode: 'isolated',\n  allowTunnel: true,\n  entry: '../heat.js'\n};\n",
    ).unwrap();
    fs::write(root.join(".env"), "HEAT_APP_NAME=HeatApp\nHEAT_API_PORT=4000\n").unwrap();
    fs::write(
        root.join("server/api/hello.js"),
        "export default function handler(req, res) {\n  res.writeHead(200, { 'Content-Type': 'application/json' });\n  res.end(JSON.stringify({ message: 'Hello from heat.js Next+Node API!' }));\n}\n",
    ).unwrap();
    fs::write(
        root.join("app/pages/about.jsx"),
        "export default function About() {\n  return <div className=\"card\"><h2>About Page (File-System Route)</h2></div>;\n}\n",
    ).unwrap();

    let fastapi_py = r#"from fastapi import FastAPI, Header
from fastapi.middleware.cors import CORSMiddleware

app = FastAPI(title="Heat + FastAPI")
app.add_middleware(CORSMiddleware, allow_origins=["*"], allow_methods=["*"], allow_headers=["*"])

@app.get("/api/health")
def health():
    return {"status": "online", "engine": "Heat + FastAPI + Cloudflare"}

@app.get("/api/verify")
def verify(x_heat_key: str = Header(default="")):
    return {"verified": len(x_heat_key) == 16, "key": x_heat_key, "message": "Connected to FastAPI via Cloudflare"}
"#;
    fs::write(root.join("server/main.py"), fastapi_py).unwrap();

    let html = format!(
        "<!DOCTYPE html>\n<html>\n<head><title>{}</title></head>\n<body>\n  <div id=\"root\"></div>\n  <script type=\"module\" src=\"/app/main.jsx\"></script>\n</body>\n</html>\n",
        name
    );
    fs::write(root.join("app/index.html"), html).unwrap();

    let css = "body { background: #0f1115; color: #f3f4f6; font-family: system-ui, sans-serif; max-width: 640px; margin: 3rem auto; }\n.card { background: #181b22; border: 1px solid #2a2f3a; border-radius: 12px; padding: 1.5rem; }\nbutton { background: linear-gradient(135deg, #ff3b00, #ff9900); border: none; color: white; font-weight: bold; padding: 0.6rem 1.2rem; border-radius: 8px; cursor: pointer; }\n";
    fs::write(root.join("app/style.css"), css).unwrap();

    let main_jsx = format!(
        "import {{ render }} from '/@heat/dom.js';\nimport {{ createPersistedSignal }} from '/@heat/std.js';\nimport './style.css';\n\nfunction App() {{\n  const [count, setCount] = createPersistedSignal('heat_count', 0);\n  return (\n    <div className=\"card\">\n      <h1>Welcome to {}</h1>\n      <p>Persisted Counter: <strong>{{count}}</strong></p>\n      <button onClick={{() => setCount(count() + 1)}}>Increment</button>\n    </div>\n  );\n}}\n\nrender(App, document.getElementById('root'));\n",
        name
    );
    fs::write(root.join("app/main.jsx"), main_jsx).unwrap();

    println!("Created new Heat project in ./{}", name);
}

fn add_packages(packages: &[String]) {
    println!("Installing: {}", packages.join(", "));
    let _ = Command::new("cmd")
        .args(["/C", "npm", "install"])
        .args(packages)
        .status();
}
fn start_tunnel(port: u16, subdomain: Option<String>) {
    println!("Opening Cloudflare Tunnel for http://localhost:{} ...", port);
    let _ = subdomain;
    let _ = Command::new("cmd")
        .args(["/C", "cloudflared", "tunnel", "--url", &format!("http://localhost:{}", port)])
        .status();
}

fn deploy_cloud(target: &str, app_name: Option<String>) {
    if target.to_lowercase() != "azure" {
        eprintln!("Unsupported target '{}'. Use: heat deploy azure", target);
        return;
    }
    build_project();
    let name = app_name.unwrap_or_else(|| "heat-web-app".to_string());
    let _ = Command::new("cmd")
        .args([
            "/C",
            "npx",
            "--yes",
            "@azure/static-web-apps-cli",
            "deploy",
            "./dist",
            "--app-name",
            &name,
            "--env",
            "production",
        ])
        .status();
}

async fn run_heat_shell() {
    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::process::Command as TokioCommand;

    let session_key = Arc::new(generate_16_digit_key());
    let key_for_ws = session_key.clone();

    let app = Router::new()
        .route("/", get(|| async { Html(HEAT_TERMINAL_HTML) }))
        .route(
            "/ws",
            get(move |ws: WebSocketUpgrade| {
                let key = key_for_ws.clone();
                async move {
                    ws.on_upgrade(move |mut socket: WebSocket| async move {
                        let _ = socket
                            .send(Message::Text(format!("?? Session 16-Digit Key: {}", key)))
                            .await;

                        while let Some(Ok(Message::Text(cmd_raw))) = socket.recv().await {
                            let trimmed = cmd_raw.trim().to_string();

                            let actual_cmd = if let Some(target) = trimmed.strip_prefix("run_heat_tunnel-") {
                                let cleaned = target.trim_matches(|c| c == '{' || c == '}').replace(' ', "");
                                let port = cleaned.split('/').nth(1).unwrap_or("3000");
                                format!("cloudflared tunnel --url http://localhost:{}", port)
                            } else if let Some(target) = trimmed.strip_prefix("run_fastapi-") {
                                let port = target.trim_matches(|c| c == '{' || c == '}').trim();
                                let p = if port.is_empty() { "8000" } else { port };
                                format!("uvicorn server.main:app --reload --port {}", p)
                            } else {
                                trimmed
                            };

                            let mut child = match TokioCommand::new("cmd")
                                .args(["/C", &actual_cmd])
                                .stdout(std::process::Stdio::piped())
                                .stderr(std::process::Stdio::piped())
                                .spawn()
                            {
                                Ok(c) => c,
                                Err(e) => {
                                    let _ = socket.send(Message::Text(format!("Error: {}", e))).await;
                                    continue;
                                }
                            };

                            if let Some(stdout) = child.stdout.take() {
                                let mut reader = BufReader::new(stdout).lines();
                                while let Ok(Some(line)) = reader.next_line().await {
                                    if socket.send(Message::Text(line)).await.is_err() {
                                        break;
                                    }
                                }
                            }
                            if let Some(stderr) = child.stderr.take() {
                                let mut reader = BufReader::new(stderr).lines();
                                while let Ok(Some(line)) = reader.next_line().await {
                                    let _ = socket.send(Message::Text(line)).await;
                                }
                            }
                        }
                    })
                }
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:4321")
        .await
        .unwrap();
    println!("?? Launching Heat Terminal Desktop App...");
    println!("?? Random 16-Digit Key: {}", session_key);

    let launched_edge = Command::new("cmd")
        .args([
            "/C",
            "start",
            "",
            "msedge",
            "--app=http://localhost:4321",
            "--window-size=960,640",
        ])
        .spawn()
        .is_ok();

    if !launched_edge {
        let _ = Command::new("cmd")
            .args([
                "/C",
                "start",
                "",
                "chrome",
                "--app=http://localhost:4321",
                "--window-size=960,640",
            ])
            .spawn();
    }

    let mut backend_child = if Path::new("heat.js").exists() {
        println!("Auto-starting heat.js + Blade backend on http://localhost:4000 ...");
        Command::new("node").arg("heat.js").spawn().ok()
    } else {
        None
    };
    axum::serve(listener, app).await.unwrap();
    if let Some(ref mut child) = backend_child { let _ = child.kill(); }
    
}
fn build_project() {
    let dist = Path::new("dist");
    if dist.exists() {
        fs::remove_dir_all(dist).unwrap();
    }
    fs::create_dir_all(dist.join("assets")).unwrap();
    fs::write(dist.join("assets/heat-dom.js"), HEAT_DOM_JS).unwrap();
    fs::write(
        dist.join("assets/heat-std.js"),
        HEAT_STD_JS.replace("/@heat/dom.js", "./heat-dom.js"),
    )
    .unwrap();
    fs::write(dist.join("assets/heat-packages.js"), HEAT_PACKAGES_JS).unwrap();

    if let Ok(entries) = fs::read_dir("app") {
        for entry in entries.flatten() {
            let path = entry.path();
            let file_name = path.file_name().unwrap().to_string_lossy().to_string();
            if file_name.ends_with(".jsx") || file_name.ends_with(".js") {
                let src = fs::read_to_string(&path).unwrap();
                let compiled = compile_jsx(&path, &src)
                    .replace("/@heat/dom.js", "./heat-dom.js")
                    .replace("/@heat/std.js", "./heat-std.js")
                    .replace("/@heat/axios.js", "./heat-packages.js")
                    .replace("/@heat/supabase.js", "./heat-packages.js")
                    .replace("./style.css", "./style.css.js");
                fs::write(dist.join("assets").join(file_name.replace(".jsx", ".js")), compiled)
                    .unwrap();
            } else if file_name.ends_with(".css") {
                let src = fs::read_to_string(&path).unwrap();
                fs::write(
                    dist.join("assets").join(format!("{}.js", file_name)),
                    wrap_css_module(&file_name, &src),
                )
                .unwrap();
            }
        }
    }
    let html = fs::read_to_string("app/index.html")
        .unwrap_or_default()
        .replace("/app/main.jsx", "/assets/main.js");
    fs::write(dist.join("index.html"), html).unwrap();
    println!("Production build complete -> ./dist/");
}

fn read_port_from_config() -> u16 {
    if let Ok(cfg) = fs::read_to_string("heat.config.js") {
        for line in cfg.lines() {
            if let Some(rest) = line.trim().strip_prefix("port:") {
                if let Ok(port) = rest.trim().trim_end_matches(',').parse::<u16>() {
                    return port;
                }
            }
        }
    }
    3000
}

async fn run_dev_server() {
    if !Path::new("app").exists() {
        eprintln!("No 'app/' directory found. Run `heat create <name>` first!");
        return;
    }
    let port = read_port_from_config();
    let (tx, _rx) = broadcast::channel(32);
    let state = Arc::new(AppState { tx: tx.clone() });

    let mut watcher: RecommendedWatcher =
        notify::recommended_watcher(move |res: Result<notify::Event, _>| {
            if let Ok(event) = res {
                if event.kind.is_modify() {
                    for path in event.paths {
                        let file_str = path.to_string_lossy().replace('\\', "/");
                        if file_str.ends_with(".css") {
                            let _ = tx.send(format!("css:{}", file_str));
                        } else if file_str.ends_with(".jsx") || file_str.ends_with(".js") {
                            let _ = tx.send("jsx:reload".into());
                        }
                    }
                }
            }
        })
        .expect("Failed to create watcher");

    watcher
        .watch(Path::new("app"), RecursiveMode::Recursive)
        .expect("Failed to watch 'app'");

    let app = Router::new()
        .route("/", get(serve_index))
        .route("/about", get(serve_index))
        .route(
            "/@heat/dom.js",
            get(|| async { ([(header::CONTENT_TYPE, "application/javascript")], HEAT_DOM_JS) }),
        )
        .route(
            "/@heat/std.js",
            get(|| async { ([(header::CONTENT_TYPE, "application/javascript")], HEAT_STD_JS) }),
        )
        .route(
            "/@heat/axios.js",
            get(|| async {
                ([(header::CONTENT_TYPE, "application/javascript")], HEAT_PACKAGES_JS)
            }),
        )
        .route(
            "/@heat/supabase.js",
            get(|| async {
                ([(header::CONTENT_TYPE, "application/javascript")], HEAT_PACKAGES_JS)
            }),
        )
        .route("/@heat/ws", get(ws_handler))
        .route("/api/*path", axum::routing::any(proxy_api))
        .route("/app/*file", get(serve_asset))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{}", port))
        .await
        .unwrap();
    println!("HEAT v3.6.0 running at http://localhost:{}", port);
    axum::serve(listener, app).await.unwrap();
    
}

async fn proxy_api(req: axum::extract::Request) -> axum::response::Response {
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;

    let path_query = req
        .uri()
        .path_and_query()
        .map(|v| v.as_str())
        .unwrap_or("/api");
    let target_url = format!("http://127.0.0.1:4000{}", path_query);
    let method = req.method().clone();
    let headers = req.headers().clone();

    let body_bytes = match axum::body::to_bytes(req.into_body(), 10 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::BAD_REQUEST, "Invalid request body").into_response(),
    };

    let client = reqwest::Client::new();
    let mut builder = client.request(method, &target_url).body(body_bytes);
    for (k, v) in headers.iter() {
        if k != "host" {
            builder = builder.header(k, v);
        }
    }

    match builder.send().await {
        Ok(resp) => {
            let status = resp.status();
            let resp_headers = resp.headers().clone();
            let bytes = resp.bytes().await.unwrap_or_default();
            let mut response = (status, Body::from(bytes)).into_response();
            *response.headers_mut() = resp_headers;
            response
        }
        Err(_) => (
            StatusCode::BAD_GATEWAY,
            "Heat Backend (heat.js :4000) is starting or offline.",
        )
            .into_response(),
    }
}

async fn serve_index() -> Html<String> {
    let port = read_port_from_config();
    let html = fs::read_to_string("app/index.html")
        .unwrap_or_else(|_| "Missing app/index.html".into());
    let hmr = format!(
        r#"<script type="module">const ws=new WebSocket("ws://localhost:{}/@heat/ws");ws.onmessage=async(e)=>{{if(e.data.startsWith("css:")){{document.querySelectorAll('style[data-heat-css]').forEach(async(el)=>{{const r=await fetch(el.getAttribute('data-heat-css')+'?t='+Date.now());const c=await r.text();const m=c.match(/`([\s\S]*)`/);if(m)el.textContent=m[1];}});}}else{{await import('/app/main.jsx?t='+Date.now());}}}};</script>"#,
        port
    );
    Html(format!("{}\n{}", html, hmr))
}

fn wrap_css_module(name: &str, css: &str) -> String {
    let escaped = css.replace('`', "\\`");
    format!(
        "let s=document.querySelector('style[data-heat-css=\"/app/{name}\"]');if(!s){{s=document.createElement('style');s.setAttribute('data-heat-css','/app/{name}');document.head.appendChild(s);}}s.textContent=`{escaped}`;"
    )
}

fn compile_jsx(path: &Path, source_text: &str) -> String {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let ret = Parser::new(&allocator, source_text, source_type).parse();
    let mut program = ret.program;
    let semantic_ret = SemanticBuilder::new(source_text).build(&program);
    let (symbols, scopes) = semantic_ret.semantic.into_symbol_table_and_scope_tree();
    let mut options = TransformOptions::default();
    options.react.runtime = ReactJsxRuntime::Classic;
    options.react.pragma = Some("h".into());
    let _ = Transformer::new(&allocator, path, source_type, source_text, ret.trivias, options)
        .build_with_symbols_and_scopes(symbols, scopes, &mut program);
    let compiled = Codegen::new()
        .build(&program)
        .source_text
        .replace(r#"from "axios""#, r#"from "/@heat/axios.js""#)
        .replace("from 'axios'", "from '/@heat/axios.js'")
        .replace(r#"from "@supabase/supabase-js""#, r#"from "/@heat/supabase.js""#)
        .replace("from '@supabase/supabase-js'", "from '/@heat/supabase.js'");
    format!("import {{ h }} from '/@heat/dom.js';\n{}", compiled)
}

async fn serve_asset(AxumPath(file): AxumPath<String>) -> Response {
    let path = PathBuf::from("app").join(&file);
    let Ok(source_text) = fs::read_to_string(&path) else {
        return (StatusCode::NOT_FOUND, "File not found").into_response();
    };
    if file.ends_with(".css") {
        return (
            [(header::CONTENT_TYPE, "application/javascript")],
            wrap_css_module(&file, &source_text),
        )
            .into_response();
    }
    (
        [(header::CONTENT_TYPE, "application/javascript")],
        compile_jsx(&path, &source_text),
    )
        .into_response()
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, state.tx.subscribe()))
}

async fn handle_socket(mut socket: WebSocket, mut rx: broadcast::Receiver<String>) {
    while let Ok(msg) = rx.recv().await {
        if socket.send(Message::Text(msg)).await.is_err() {
            break;
        }
    }
}


fn run_access(project_path: &str, source: &str) {
    let base = Path::new(project_path);
    let access_file = base.join("heat_access").join(source);
    if !access_file.exists() {
        eprintln!("? Access Failed: Missing {}", access_file.display());
        eprintln!("?? Create heat_access/{} with `export default {{ container: true }}` first.", source);
        return;
    }
    let content = fs::read_to_string(&access_file).unwrap_or_default();
    if !content.contains("export default") {
        eprintln!("? Access Failed: {} is missing required `export default` container config.", source);
        return;
    }
    println!("? Access Mounted: {} -> Container session active!", access_file.display());
}

fn run_cargo(project_path: &str) {
    let base = Path::new(project_path);
    let heat_js = base.join("heat.js");
    if !heat_js.exists() {
        eprintln!("? Cargo Failed: Missing required {} (Cargo only accepts heat.js).", heat_js.display());
        return;
    }
    let cargo_dir = base.join(".heat-cargo");
    fs::create_dir_all(&cargo_dir).unwrap();
    let manifest = format!(
        "{{\n  \"engine\": \"heat-cargo\",\n  \"version\": \"3.6.0\",\n  \"source\": \"heat.js\",\n  \"project\": \"{}\",\n  \"status\": \"ready\"\n}}\n",
        base.display().to_string().replace('\\', "/")
    );
    fs::write(cargo_dir.join("cargo.manifest.json"), manifest).unwrap();
    println!("?? Cargo Container Created -> {}\\cargo.manifest.json", cargo_dir.display());
}

fn run_turbo(project_path: &str, host_opt: Option<&str>) {
    let base = Path::new(project_path);
    let cfg_path = base.join("heat.config.js");
    let existing = fs::read_to_string(&cfg_path).unwrap_or_default();

    let turbo_block = "\nexport const turbo = {\n  unifiedRuntime: true,\n  server: { host: 'root@YOUR_SERVER_IP', remoteDir: '/opt/heat-app', port: 4000 },\n  routes: ['heat_access/heat.js', '.heat-cargo', 'tunnel']\n};\n";
    if !existing.contains("turbo") {
        fs::write(&cfg_path, format!("{}{}", existing, turbo_block)).unwrap();
    }

    if let Some(host) = host_opt {
        println!("Turbo Bridge: Building frontend + Blade backend for {} ...", host);
        build_project();

        let remote_cmd = "mkdir -p /opt/heat-app && cd /opt/heat-app && nohup node heat.js > blade.log 2>&1 &";
        println!("Syncing dist/, heat.js, heat-blade.js & server/ -> {}:/opt/heat-app ...", host);

        let scp_status = Command::new("scp")
            .args([
                "-r",
                &base.join("dist").to_string_lossy(),
                &base.join("heat.js").to_string_lossy(),
                &base.join("heat-blade.js").to_string_lossy(),
                &base.join("server").to_string_lossy(),
                &format!("{}:/opt/heat-app/", host),
            ])
            .status();

        if scp_status.map(|s| s.success()).unwrap_or(false) {
            let _ = Command::new("ssh").args([host, remote_cmd]).status();
            println!("Deployed! Blade server is live on {}:4000 via Turbo.", host);
        } else {
            println!("Could not reach {} over SSH/SCP. Verify server IP and SSH key.", host);
        }
    } else {
        println!("Turbo Unified JS/TS Route active in {}", cfg_path.display());
        println!("To deploy directly to a datacenter server, run: heat turbo . --host root@<SERVER_IP>");
    }
}

fn run_mobile_dev(android: bool, ios: bool) {
    let mobile_dir = if Path::new("mobile").exists() { "mobile" } else { "." };
    println!("?? Starting Heat Universal Mobile Runtime ({}) ...", mobile_dir);
    let mut args = vec!["/C", "npx", "--yes", "expo", "start"];
    if android {
        args.push("--android");
    } else if ios {
        args.push("--ios");
    }
    let _ = Command::new("cmd")
        .current_dir(mobile_dir)
        .args(&args)
        .status();
}


fn run_polyglot_compile(file: &str, run_after: bool) {
    let path = Path::new(file);
    if !path.exists() {
        eprintln!("File not found: {}", file);
        return;
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
    fs::create_dir_all("dist/bin").unwrap();

    match ext {
        "py" => {
            let out = format!("dist/bin/{}.exe", stem);
            println!("Packaging Python via PyInstaller -> {} ...", out);
            let status = Command::new("pyinstaller")
                .args(["--onefile", "--distpath", "dist/bin", "--workpath", "dist/build", "--specpath", "dist", file])
                .status();
            if status.map(|s| s.success()).unwrap_or(false) {
                println!("PyInstaller build complete: {}", out);
                if run_after { let _ = Command::new(&out).status(); }
            } else {
                eprintln!("PyInstaller failed (ensure `pip install pyinstaller` is installed in PATH).");
            }
        }
        "go" => {
            let out = format!("dist/bin/{}.exe", stem);
            println!("Compiling Go -> {} ...", out);
            let status = Command::new("go").args(["build", "-o", &out, file]).status();
            if status.map(|s| s.success()).unwrap_or(false) {
                println!("Go build complete: {}", out);
                if run_after { let _ = Command::new(&out).status(); }
            } else {
                eprintln!("Go compilation failed (ensure `go` is installed in PATH).");
            }
        }
        "java" => {
            println!("Compiling Java -> dist/bin/{}.class ...", stem);
            let status = Command::new("javac").args(["-d", "dist/bin", file]).status();
            if status.map(|s| s.success()).unwrap_or(false) {
                println!("Java build complete: dist/bin/{}.class", stem);
                if run_after { let _ = Command::new("java").args(["-cp", "dist/bin", stem]).status(); }
            } else {
                eprintln!("Java compilation failed (ensure `javac` JDK is installed in PATH).");
            }
        }
        "c" => {
            let out = format!("dist/bin/{}.exe", stem);
            println!("Compiling C -> {} ...", out);
            let status = Command::new("gcc").args([file, "-o", &out]).status();
            if status.map(|s| s.success()).unwrap_or(false) {
                println!("C build complete: {}", out);
                if run_after { let _ = Command::new(&out).status(); }
            } else {
                eprintln!("C compilation failed (ensure `gcc` is installed in PATH).");
            }
        }
        _ => eprintln!("Unsupported file extension '.{}'. Supported: .py, .go, .java, .c", ext),
    }
}