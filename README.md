<p align="center">
  <img src="art/logo_wordmark.png" alt="NEONWORKSPACE" width="560" />
</p>

<p align="center"><b>All your workspaces in one neon window: game engines, code projects, AI agent folders, notes and music.<br/>
It recognises each one, shows it the way that kind of project should look, and lets you browse and edit side by side.</b><br/>
Part of <b>NeonTools</b>. Windows and macOS (Apple Silicon).</p>

<p align="center"><img src="art/splash.png" alt="" width="860" /></p>

---

## Quick start

1. **Download** from [Releases](../../releases/latest):
   - **Windows:** run `NEONWORKSPACE_<version>_x64-setup.exe`.
   - **macOS:** open `NEONWORKSPACE_<version>_aarch64.dmg` and drag NEONWORKSPACE to Applications.
2. Press **+ Add workspace** and pick a project folder. NEONWORKSPACE scans it and decides what it is (Unity project, Tauri app, Python ML repo, Obsidian vault…).
3. **Or let your agent do it:** open **Settings › Agent & CLI** and follow the three steps. Then Claude Code (or any agent) can run `neonws add .` or use the MCP tool `add_workspace`.
4. Closing the window hides it to the tray. Bring it back with <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>W</kbd> or the tray icon. It does not start at login unless you turn that on.

<p align="center"><img src="docs/img/neonworkspace-guide.png" alt="Quick guide: workspaces rail, project facts, quick actions, panes, editor" width="980" /></p>
<p align="center"><sub>Shown with demo data.</sub></p>

### The window
| Part | What it does |
|---|---|
| **Workspaces rail** | Every workspace, grouped by its detected type, with pinned ones on top. Coloured dots are extra badges (for example a Unity project that is also a Git repo and an AI-agent workspace). Type in the filter box (<kbd>Ctrl</kbd>+<kbd>K</kbd>) to search names, paths, types and tags. Right-click to pin, rename, open or remove. Removing never touches the folder. |
| **Workspace card** | The type chip and badges, the path (click to copy), and facts from the template: Git branch, ahead/behind, changed files and last commit; engine or language version; packages, scenes, agents and skills; size on disk with the build/cache share; and last activity. |
| **Quick actions** | One-click buttons the template adds: *Open in Unity 6000.x*, `npm run dev`, `cargo run`, *Edit CLAUDE.md*, plus terminal, VS Code and file manager for every workspace. |
| **Quick folders** | The folders that matter for this type (`Assets/Scripts`, `src-tauri/src`, `notebooks`…). Click opens one in the focused pane; <kbd>Shift</kbd>+click opens it in a new pane. |
| **Panes** | As many folders side by side as you need (**+ PANE**). Each pane has a breadcrumb, up, new folder, new file, terminal and close. Build and cache folders (`Library`, `node_modules`, `target`, `.venv`…) are dimmed, or hidden if you prefer. Panes refresh by themselves when files change on disk. |
| **Editor drawer** | Double-click a text file to edit it in tabs, with line numbers, find (<kbd>Ctrl</kbd>+<kbd>F</kbd>) and save (<kbd>Ctrl</kbd>+<kbd>S</kbd>). Line endings are kept. Markdown has a preview mode, and images open as a preview. Other files open in their default app. |

### Files: mouse and keys
| Action | How |
|---|---|
| Move | Drag files onto another pane, a folder row or a breadcrumb |
| Copy | Hold <kbd>Ctrl</kbd> while dropping, or <kbd>Ctrl</kbd>+<kbd>C</kbd> then <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Cut / paste | <kbd>Ctrl</kbd>+<kbd>X</kbd> then <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Rename | <kbd>F2</kbd> |
| Delete | <kbd>Del</kbd> moves to the Recycle Bin / Trash (always recoverable) |
| New file / folder | <kbd>Ctrl</kbd>+<kbd>N</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> |
| Open / up | <kbd>Enter</kbd> or double-click / <kbd>Backspace</kbd> |
| Select | Click, <kbd>Ctrl</kbd>+click, <kbd>Shift</kbd>+click, <kbd>Ctrl</kbd>+<kbd>A</kbd>, arrow keys |
| More | Right-click: open with default app, VS Code, terminal here, show in file manager, copy path |

Name clashes never overwrite: a copy becomes `name (2).ext`.

## Templates

A folder can match several templates. The highest-priority match is the main type and the others become badges.

| Group | Templates |
|---|---|
| **Game engines** | Unity (version, packages, scenes, open in the matching editor) · Unreal (`.uproject`) · Godot (`project.godot`) |
| **AI / agents** | ComfyUI install · ML / data (notebooks, `requirements`, `.venv`) · AI agent workspace (`CLAUDE.md`, `AGENTS.md`, `.claude`, `.codex`, `.cursor`, skills) |
| **Code projects** | Tauri app · Node / JS (npm scripts as buttons) · Rust (`cargo run` / `cargo test`) · Python · Go · .NET · Java / Kotlin (JVM) · Xcode · Web · Git repo |
| **Creative & notes** | Blender · Music / DAW sessions (Ableton, FL Studio, Reaper…) · Obsidian vault · Documents |
| Anything else | Folder: still browsable, editable and pinnable |

## Agents: CLI and MCP

**Settings › Agent & CLI** installs the `neonws` command for your user and gives you the MCP command to copy.

```text
neonws add <path> [--name NAME] [--tag TAG]   register a workspace (the open window updates live)
neonws list [--json]                          list workspaces
neonws info <path>                            what NEONWORKSPACE detects in a folder
neonws open <path>                            show the window on that workspace / folder
neonws remove <path|id>                       forget a workspace (files untouched)
neonws mcp                                    MCP server on stdio
```

Register the MCP server with Claude Code (the exact command, with your install path, is shown in Settings):

```text
claude mcp add neonworkspace --scope user -- "<path to neonworkspacemanager.exe>" mcp
```

MCP tools: `list_workspaces`, `add_workspace`, `remove_workspace`, `describe_workspace`, `open_in_app`.

<p align="center"><img src="docs/img/neonworkspace-agent.png" alt="Agent setup: CLI, MCP server, CLAUDE.md snippet" width="980" /></p>

## Works with the other Neon apps

The NeonTools apps can see each other's windows and arrange themselves so they never overlap. Nothing needs setting up.

- **NEONREMEMBER** and **NEONCAP** sit in the **bottom-right corner, right above the taskbar**, stacked on top of each other. Whichever you opened first sits at the bottom. Close one and the others slide down. If the screen is too short for both, the newer one gets a little shorter, or moves into a second column.
- **NEONCLIPBOARD** docks to its edge right beside that corner stack.
- **Big windows** (NEONTASKS, NEONWORKSPACE, NEONDISK) keep out of the space those panels use. The maximize button fills only the free area, and a window that had to shrink grows back when a panel closes. Drop one next to another Neon window and it snaps alongside.
- If you have Windows' **Text size** setting enlarged, the narrow panels zoom their contents to fit instead of cutting text off.

<p align="center"><img src="docs/img/neon-docking.png" alt="Neon apps docked together: corner stack, clipboard beside it, big window making room" width="980" /></p>

## Data and privacy

Everything stays on your machine. The workspace list and settings are stored in `registry.json` in your app-data folder (`%APPDATA%\NeonWorkspace` on Windows, `~/Library/Application Support/NeonWorkspace` on macOS). NEONWORKSPACE never uploads anything. Deletes always go to the Recycle Bin / Trash.

## Build from source

```powershell
npm install
npm run tauri dev     # run
npm run tauri build   # installer in src-tauri/target/release/bundle
```

Requires Rust (stable) and Node 18+. Built with Tauri 2.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
