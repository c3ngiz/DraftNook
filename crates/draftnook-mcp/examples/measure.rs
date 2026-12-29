//! Run a trusted client against a blank document on a temporary loopback MCP server.
//! Pass a new output directory, then the client program and its arguments.
//! See examples/mcp-benchmark for a client that measures token use.
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use draftnook_doc::Document;
use draftnook_editor::Editor;
use draftnook_mcp::{Design, Server, new_token};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let output = args
        .next()
        .ok_or("Pass an output directory and a client command.")?;
    let program = args.next().ok_or("Pass an MCP client command.")?;
    let directory = Path::new(&output);
    std::fs::create_dir(directory).map_err(|error| {
        io::Error::other(format!(
            "Cannot create {} ({error}). Choose a new output directory.",
            directory.display()
        ))
    })?;
    let token = new_token()?;
    let (wake, ready) = mpsc::channel();
    let server = Server::start(0, &token, move || _ = wake.send(()))?;
    let mut editor = Editor::new(Document::new());
    let mut client = Command::new(program)
        .args(args)
        .env("DRAFTNOOK_URL", server.url())
        .env("DRAFTNOOK_TOKEN", token)
        .env("DRAFTNOOK_OUTPUT", directory)
        .spawn()?;
    loop {
        if let Some(status) = client.try_wait()? {
            if !status.success() {
                return Err(io::Error::other(format!("MCP client failed with {status}")).into());
            }
            break;
        }
        let _ = ready.recv_timeout(Duration::from_millis(20));
        server.answer(Some(Design::new(&mut editor, "Benchmark")));
    }
    drop(server);
    let thumbnail = render(&editor, 0.25)?;
    let path = directory.join("design.dnk");
    draftnook_file::save(editor.source(), Some(&thumbnail), &path)?;
    let saved = Editor::new(draftnook_file::open(&path)?);
    let png = render(&saved, 1.0)?;
    std::fs::write(directory.join("reopened.png"), png)?;
    std::fs::write(
        directory.join("layers.json"),
        serde_json::to_vec(saved.source())?,
    )?;
    println!("Reopened {} layers.", saved.source().nodes().count());
    Ok(())
}

fn render(editor: &Editor, scale: f64) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let doc = editor.document();
    let page = doc.page(editor.page()).ok_or("Missing page")?;
    let scene = draftnook_scene::build_layers(doc, &page.children, editor.fonts());
    let area = scene.bounds().ok_or("Nothing to render")?;
    Ok(draftnook_export::png_of(&scene, area, scale)?)
}
