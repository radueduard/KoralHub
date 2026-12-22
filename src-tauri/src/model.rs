//! Portable project schema — the Koral equivalent of the old `config.gfxproj`.
//!
//! Everything in [`ProjectConfig`] is platform- and machine-independent, so a project
//! cloned from a git link resolves identically on Windows, macOS and Linux. Per-user and
//! per-machine state — the selected build profile, absolute build directories, the chosen
//! IDE — is deliberately kept OUT of this struct and lives in the Hub's local cache instead.
//! That split is what lets "clone the link and run" work across machines.
#![allow(dead_code)]

use serde::{Deserialize, Serialize};

/// A project's committed metadata (`koral.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectConfig {
    /// Schema version, so the Hub can migrate older project files forward.
    pub schema_version: u32,
    pub name: String,
    /// Accent color, linear RGB in [0, 1].
    pub color: [f32; 3],
    /// Koral framework release this project builds against. The Hub resolves this to a
    /// prebuilt, per-platform SDK, downloading it if the machine doesn't have it yet.
    pub framework_version: String,
    /// Which kind of app this is. Decides the scaffolded sources, the entry point the library
    /// exports, and — because a Job has no window — which run settings even apply.
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub rendering: Rendering,
    /// Where the scene's own assets and shaders live, relative to the project root. The runtime
    /// reads this file itself and resolves relative texture/model/shader paths against these
    /// directories, so nothing here has to be passed on a command line.
    #[serde(default)]
    pub paths: Paths,
    /// Extra vcpkg ports the project's own source needs, *beyond* what the SDK already provides.
    ///
    /// Empty for a fresh project, and empty is the common case: the SDK vendors everything its
    /// public headers expose (glm, imgui, spdlog, fmt), so a scene that only uses Koral needs no
    /// package manager at all. This list is what decides whether vcpkg is set up — see
    /// `scaffold::vcpkg_toolchain`. The ABI baseline is NOT stored here; it is inherited from the
    /// resolved SDK's manifest so Hub and framework versions can version independently.
    #[serde(default)]
    pub libraries: Vec<Library>,
    /// Koral modules the runtime loads for this project — optional engine features (cameras,
    /// importers, ...) shipped as shared libraries, named here by bare name ("koral-camera",
    /// decorated per platform by the runtime) or project-relative path. The runtime reads this
    /// list itself; the Hub only edits it. Order does not matter — the runtime sorts modules by
    /// their declared dependencies — but every module must be listed, including the dependencies
    /// of other modules. Skipped when empty so older projects are not churned.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<String>,
    /// What of the GPU the project needs ("required") and uses where present ("optional"), by the
    /// runtime's feature names ("AtomicFloat32", "ShaderInt64"). Carried through untouched — the Hub
    /// does not edit it — and skipped when empty so older projects are not churned.
    #[serde(default, skip_serializing_if = "Features::is_empty")]
    pub features: Features,
    /// What the project's scenes are written in. C++ builds a scene library with CMake and runs it on
    /// the C++ runtime; Kotlin is a Gradle build. Skipped for C++, so every project from before there
    /// was a choice reads and writes as it did.
    #[serde(default, skip_serializing_if = "Language::is_cpp")]
    pub language: Language,
    /// Which of the scene library's scenes the runtime opens (a library can offer several, on the
    /// v2 line). Unset opens the first the library lists. Skipped when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// How the project is built, for one that is more than a scene library — an engine with modules,
    /// tests and tools of its own. Absent for every project the Hub scaffolded: the Hub owns their
    /// `CMakeLists.txt`. Skipped when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<Build>,
}

/// A project that writes its own build, and which of its targets ▶ runs.
///
/// The Hub still writes the machine-local `CMakePresets.json` (the SDK's paths, `KORAL_RUNTIME`) and
/// the IDE run configurations; it only stops writing — and ignoring — `CMakeLists.txt`. The
/// project's own CMake has to meet the scaffold's contract: `find_package(Koral)` through the
/// preset's `CMAKE_PREFIX_PATH`, and the scene library at the top of the build directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Build {
    /// The project's `CMakeLists.txt` is its own: never generated, never git-ignored.
    #[serde(default, rename = "ownCMakeLists")]
    pub own_cmake_lists: bool,
    /// The CMake target whose library ▶ and the IDEs run. Unset means the project's name, as for a
    /// scaffolded project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

impl ProjectConfig {
    /// Whether the project writes its own `CMakeLists.txt`. @see Build
    pub fn owns_cmake_lists(&self) -> bool {
        self.build.as_ref().is_some_and(|b| b.own_cmake_lists)
    }

    /// The CMake target that builds the scene library to run: [`Build::target`], else the name.
    pub fn scene_target(&self) -> &str {
        self.build
            .as_ref()
            .and_then(|b| b.target.as_deref())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or(&self.name)
    }
}

impl ProjectConfig {
    pub const SCHEMA_VERSION: u32 = 1;

    /// A fresh project pins ImGui's layout file to the project root, matching the runtime's own
    /// default location. Written explicitly so it is visible in `koral.json` — the one place a user
    /// changes it, since the Hub does not expose it in the UI.
    pub const DEFAULT_IMGUI_INI: &str = "imgui.ini";

    /// A fresh project: default rendering settings, and **no** external packages.
    pub fn new(
        name: impl Into<String>,
        framework_version: impl Into<String>,
        color: [f32; 3],
        kind: Kind,
    ) -> Self {
        let mut rendering = Rendering::default();
        rendering.window.imgui_ini = Self::DEFAULT_IMGUI_INI.to_string();
        Self {
            schema_version: Self::SCHEMA_VERSION,
            name: name.into(),
            color,
            framework_version: framework_version.into(),
            kind,
            rendering,
            paths: Paths::default(),
            libraries: Vec::new(),
            modules: Vec::new(),
            features: Features::default(),
            language: Language::default(),
            scene: None,
            build: None,
        }
    }
}

/// The language a project's scenes are written in. Serialized as `"c++"` / `"kotlin"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "c++")]
    Cpp,
    #[serde(rename = "kotlin")]
    Kotlin,
    /// What Koral ran once and does not any more. Only read, so that a project written in it is still
    /// listed and can say so, rather than vanish: nothing makes, builds, runs or opens one.
    #[serde(rename = "csharp")]
    CSharp,
}

impl Language {
    pub fn is_cpp(&self) -> bool {
        *self == Language::Cpp
    }

    /// The serialized form — `"c++"`, `"kotlin"` — for keying per-language settings.
    pub fn tag(self) -> &'static str {
        match self {
            Language::Cpp => "c++",
            Language::CSharp => "csharp",
            Language::Kotlin => "kotlin",
        }
    }

    /// How the language is written for people.
    pub fn label(self) -> &'static str {
        match self {
            Language::Cpp => "C++",
            Language::CSharp => "C#",
            Language::Kotlin => "Kotlin",
        }
    }

    /// The languages Koral runs.
    pub const ALL: [Language; 2] = [Language::Cpp, Language::Kotlin];

    /// `Ok` for a language Koral runs, or why it does not.
    pub fn check_runs(self) -> Result<(), String> {
        if self == Language::CSharp {
            return Err("this project is written in C#, which Koral no longer runs: its scenes are C++ or Kotlin. \
                        Its files are as you left them."
                .into());
        }
        Ok(())
    }
}

/// The shapes a Koral library can take.
///
/// The engine tells apps apart by which symbol it finds exported — `CreateScene` or `CreateJob` —
/// so a project is one or the other, never both. A Module exports a third pair
/// (`korModuleDescriptor`/`korCreateModule`) and is not an app at all: it is loaded *by* projects
/// that name it under `"modules"` in their koral.json.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Kind {
    /// A realtime app: owns a window, runs an Update/Render loop until closed.
    #[default]
    Scene,
    /// A windowless app: `Run()` once to completion on a headless device context, then exit.
    /// Offscreen rendering, compute, asset processing.
    Job,
    /// A reusable engine feature (cameras, physics, importers…) other projects load at runtime.
    /// Builds like any project, but cannot run on its own — there is no app to start.
    Module,
}

impl Kind {
    /// Does this kind open a window? Job runs on `Context::InitHeadless` and a Module never runs
    /// by itself, so the window settings are meaningless for both — the Hub neither passes nor
    /// offers them.
    pub fn has_window(self) -> bool {
        matches!(self, Kind::Scene)
    }

    /// Can ▶ launch this on its own? A Module is loaded by other projects, so the only way to see
    /// it working is to run a project that lists it.
    pub fn is_runnable(self) -> bool {
        !matches!(self, Kind::Module)
    }
}

/// Where the project's content lives, as a search list rather than a single folder: a project can
/// keep its own `assets/` while also pulling from a shared library of models next door.
///
/// Entries are project-relative (not absolute) so the project stays portable across machines — the
/// runtime resolves them against this file's own directory. They are searched in order, and the
/// engine's built-in content is searched after all of them, so a project can shadow a stock asset
/// by name without losing access to the rest.
///
/// An absolute entry is allowed and used as written; it just makes the project non-portable.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paths {
    /// Searched for relative texture and model paths.
    #[serde(default = "default_asset_dirs", alias = "assetsDir",
            deserialize_with = "one_or_many")]
    pub asset_directories: Vec<String>,
    /// Searched for relative shader paths, `#include`s and Slang module imports.
    #[serde(default = "default_shader_dirs", alias = "shadersDir",
            deserialize_with = "one_or_many")]
    pub shader_directories: Vec<String>,
    /// Searched for the libraries named in [`ProjectConfig::modules`], ahead of the modules that
    /// ship with the framework — so a project can carry (or override) a module by dropping its
    /// build in one of these. Empty is the common case: bare module names resolve against the
    /// framework's own module directory without any configuration. Skipped when empty so older
    /// projects are not churned.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub module_directories: Vec<String>,
}

fn default_asset_dirs() -> Vec<String> {
    vec!["assets".into()]
}

fn default_shader_dirs() -> Vec<String> {
    vec!["shaders".into()]
}

/// Accept either a bare string or a list of them.
///
/// These were single strings (`"assetsDir": "assets"`) before they became search lists. Projects
/// scaffolded back then still have that shape on disk, and they must keep loading — a project that
/// silently stopped finding its own textures would be a miserable thing to debug. The `alias` above
/// accepts the old key; this accepts the old value.
fn one_or_many<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }

    Ok(match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(dir) => vec![dir],
        OneOrMany::Many(dirs) => dirs,
    })
}

impl Default for Paths {
    /// Matches the folders `project::create` scaffolds.
    fn default() -> Self {
        Self {
            asset_directories: default_asset_dirs(),
            shader_directories: default_shader_dirs(),
            module_directories: Vec::new(),
        }
    }
}

/// Ports an SDK that does not list its own (`providedPorts` in its capabilities) vendors and hands to
/// consumers through `Koral::Koral` — every SDK before v2 dropped glm and imgui.
///
/// A project must not declare these: they arrive with the framework (see `Koral::vendored` in the
/// SDK's `KoralConfig.cmake`), and listing them would drag in vcpkg to resolve packages the build
/// never needed — and risk linking a second, ABI-incompatible copy alongside the SDK's.
///
/// Early projects were seeded with exactly this set; [`crate::project::load`] drops whichever of them
/// the project's SDK provides.
pub const SDK_PROVIDED_PORTS: &[&str] = &["glm", "imgui", "spdlog", "fmt"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rendering {
    pub api: Api,
    /// Linux windowing system a Scene opens on; ignored on Windows and macOS. The runtime turns
    /// this into a GLFW init hint before `glfwInit()` — `auto` keeps GLFW's own choice (Wayland
    /// when a Wayland session is present, X11 otherwise). OpenGL — a v1 backend — always runs on
    /// X11/XWayland regardless, so a `wayland` request there is ignored by the runtime with a warning.
    ///
    /// A per-machine `--platform` override still rides in on the launch (see `builder::runtime_args`)
    /// and wins over this; this is the project's committed default, editable in the settings panel.
    #[serde(default)]
    pub platform: Platform,
    pub window: Window,
}

impl Default for Rendering {
    fn default() -> Self {
        Self { api: Api::Vulkan, platform: Platform::default(), window: Window::default() }
    }
}

/// The graphics backend. Which ones a framework has is its [`Capabilities::apis`]: both on the v1
/// line, only Vulkan on v2, whose runtime refuses a project asking for OpenGL.
///
/// [`Capabilities::apis`]: crate::framework::Capabilities
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum Api {
    OpenGL,
    Vulkan,
}

/// Windowing system, spelled exactly as the runtime's `rendering.platform` / `--platform` accepts
/// it. Serialized lowercase (`auto` / `x11` / `wayland` / `none`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    /// Let GLFW pick, matching the runtime's own default.
    #[default]
    Auto,
    X11,
    Wayland,
    /// No windowing system, on any OS: offscreen scenes only (a v2 runtime). The Hub never offers
    /// it, but reads a project that says it rather than refusing the file.
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub width: u32,
    pub height: u32,
    pub resizable: bool,
    pub fullscreen: bool,
    pub borderless: bool,
    pub transparent: bool,
    /// Defaults to on, matching the runtime's own default. Projects written before this field
    /// existed get the same behaviour they had.
    #[serde(default = "default_true")]
    pub vsync: bool,
    /// Where Dear ImGui persists its layout (window positions, docking), project-relative — the
    /// runtime resolves it against `koral.json`'s directory. A fresh project pins it to `imgui.ini`
    /// at the project root; empty means the runtime's own default, which is that same file. The Hub
    /// carries whatever is here through untouched and does not edit it in the UI: relocating the
    /// layout file is a hand edit. Skipped when empty so older projects are not churned.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub imgui_ini: String,
    /// The formats to present in, most wanted first ("BGRA8_SRGB", "BGRA8_UNORM", "RGBA8_SRGB",
    /// "RGBA8_UNORM"); the runtime uses the first the display offers. Empty means the runtime's own
    /// list. Carried through untouched like `imgui_ini`: choosing them is a hand edit, and an empty
    /// list is not written so older projects are not churned.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formats: Vec<String>,
}

fn default_true() -> bool {
    true
}

impl Default for Window {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            resizable: true,
            fullscreen: false,
            borderless: false,
            transparent: false,
            vsync: true,
            // Empty by default so loading an older project that lacks the key does not invent one;
            // a *fresh* project pins it explicitly in `ProjectConfig::new`.
            imgui_ini: String::new(),
            formats: Vec::new(),
        }
    }
}

/// An external package the project's own source needs, and how CMake gets at it.
///
/// The port name alone is not enough to *use* a library: `nlohmann-json` is found as
/// `nlohmann_json` and linked as `nlohmann_json::nlohmann_json`, and there is no rule that derives
/// one from the other. So the CMake names travel with the project rather than being looked up on
/// whichever machine happens to be building — the Hub fills them in from the port's `usage` file
/// when it is added, and they stay editable for the ports that ship no usage file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub vcpkg_port: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub min_version: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    /// What `find_package()` is called with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<String>,
    /// What `target_link_libraries()` is given, verbatim — a name, or a generator expression the
    /// port recommends. Legitimately empty for a header-only port that exposes only an include
    /// directory.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<String>,
}

impl Library {
    /// The packages to find. Falls back to the port name for a project written before these
    /// fields existed, or edited by hand — a guess, but a better one than emitting nothing and
    /// leaving the build to fail on a missing header instead of a named package.
    pub fn cmake_packages(&self) -> Vec<String> {
        if self.packages.is_empty() {
            vec![self.vcpkg_port.clone()]
        } else {
            self.packages.clone()
        }
    }

    /// The targets to link. Empty stays empty *only* when the project says so explicitly — a
    /// header-only port is a real case, but so is an old entry that predates the field, and the
    /// two are told apart by whether `packages` was recorded alongside.
    pub fn cmake_targets(&self) -> Vec<String> {
        if self.packages.is_empty() && self.targets.is_empty() {
            vec![format!("{}::{}", self.vcpkg_port, self.vcpkg_port)]
        } else {
            self.targets.clone()
        }
    }
}

#[cfg(test)]
mod contract_tests {
    use super::*;

    /// Print the exact koral.json a fresh project gets. This is the document the engine has to
    /// parse — see `ProjectConfig.ParsesADocumentInTheShapeTheHubWrites` on the engine side.
    #[test]
    fn dump_fresh_project_config() {
        let cfg = ProjectConfig::new("MyProject", "0.0.1", [0.55, 0.72, 0.61], Kind::Scene);
        println!("{}", serde_json::to_string_pretty(&cfg).unwrap());
    }

    /// `"none"` is the runtime's for an offscreen-only project (headless servers, tests, scenes
    /// run with no display): the Hub must read such a project, and write it back as it was.
    #[test]
    fn platform_none_round_trips() {
        let cfg: ProjectConfig = serde_json::from_str(
            r#"{ "schemaVersion":1, "name":"Server", "color":[1,0,0], "frameworkVersion":"0.0.9",
                 "rendering": { "api": "Vulkan", "platform": "none",
                   "window": { "width": 8, "height": 8, "resizable": false, "fullscreen": false,
                               "borderless": false, "transparent": false } } }"#,
        )
        .expect("a project with no windowing system should parse");
        assert_eq!(cfg.rendering.platform, Platform::None);
        assert!(serde_json::to_string(&cfg).unwrap().contains(r#""platform":"none""#));
    }

    /// The modules list is the runtime's feature switch; the Hub carrying it through a load/save
    /// round trip is what makes editing any *other* setting safe for a project that uses modules.
    #[test]
    fn modules_survive_a_round_trip() {
        let cfg: ProjectConfig = serde_json::from_str(
            r#"{ "schemaVersion":1, "name":"Modular", "color":[1,0,0], "frameworkVersion":"0.0.9",
                 "modules": ["koral-camera", "modules/libphysics.so"],
                 "paths": { "moduleDirectories": ["modules"] } }"#,
        )
        .expect("a config with modules should parse");
        assert_eq!(cfg.modules, vec!["koral-camera", "modules/libphysics.so"]);
        assert_eq!(cfg.paths.module_directories, vec!["modules".to_string()]);

        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("koral-camera"), "saving must not drop the modules list");
        assert!(json.contains("moduleDirectories"));
    }

    /// A project that owns its CMakeLists says so in koral.json; the Hub must carry that through a
    /// load/save round trip, or the next build would overwrite the project's own build with the
    /// scaffold's.
    #[test]
    fn an_own_build_survives_a_round_trip() {
        let cfg: ProjectConfig = serde_json::from_str(
            r#"{ "schemaVersion":1, "name":"KoralEngine", "color":[1,0,0], "frameworkVersion":"source",
                 "scene": "Editor",
                 "build": { "ownCMakeLists": true, "target": "KoralEditor" } }"#,
        )
        .expect("a config with a build section should parse");
        assert!(cfg.owns_cmake_lists());
        assert_eq!(cfg.scene_target(), "KoralEditor");

        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains(r#""build":{"ownCMakeLists":true,"target":"KoralEditor"}"#), "{json}");
    }

    /// Without a build section the Hub owns the CMakeLists, and runs the library named after the project.
    #[test]
    fn a_scaffolded_project_has_no_build_section() {
        let cfg = ProjectConfig::new("Plain", "0.0.9", [0.0, 0.0, 0.0], Kind::Scene);
        assert!(!cfg.owns_cmake_lists());
        assert_eq!(cfg.scene_target(), "Plain");
        assert!(!serde_json::to_string(&cfg).unwrap().contains("\"build\""));
    }

    /// A project with no modules must not gain the keys just because the Hub saved it.
    #[test]
    fn absent_modules_stay_absent() {
        let cfg = ProjectConfig::new("Plain", "0.0.9", [0.0, 0.0, 0.0], Kind::Scene);
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(!json.contains("\"modules\""));
        assert!(!json.contains("moduleDirectories"));
    }

    /// The Module kind serializes as plain "Module" and round-trips; its flags say what the UI
    /// and builder need them to: buildable, not runnable, no window.
    #[test]
    fn module_kind_round_trips_and_is_not_runnable() {
        let cfg = ProjectConfig::new("Cameras", "0.0.9", [0.1, 0.2, 0.3], Kind::Module);
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("\"kind\":\"Module\""));

        let back: ProjectConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.kind, Kind::Module);
        assert!(!back.kind.is_runnable());
        assert!(!back.kind.has_window());
        assert!(Kind::Scene.is_runnable() && Kind::Job.is_runnable());
    }

    /// The exact document shipped with the CameraDemo sample project, which is also the shape a
    /// hand-written module-using project takes. `list_recent_projects` drops a project whose
    /// config fails to parse, so a missing required key here would show up only as a card that
    /// silently never appears — this is the test that catches it instead.
    #[test]
    fn parses_the_camera_demo_project() {
        let cfg: ProjectConfig = serde_json::from_str(
            r#"{
              "schemaVersion": 1,
              "name": "CameraDemo",
              "color": [0.31, 0.76, 0.79],
              "frameworkVersion": "0.0.10",
              "kind": "Scene",
              "rendering": {
                "api": "Vulkan",
                "platform": "auto",
                "window": { "width": 1280, "height": 720, "resizable": true,
                            "fullscreen": false, "borderless": false, "transparent": false,
                            "vsync": true, "imguiIni": "imgui.ini" }
              },
              "paths": {
                "assetDirectories": ["assets"],
                "shaderDirectories": ["shaders"]
              },
              "libraries": [],
              "modules": ["koral-camera"]
            }"#,
        )
        .expect("the shipped CameraDemo config must load");

        assert_eq!(cfg.name, "CameraDemo");
        assert_eq!(cfg.kind, Kind::Scene);
        assert!(cfg.kind.is_runnable());
        assert_eq!(cfg.modules, vec!["koral-camera".to_string()]);
        assert_eq!(cfg.paths.shader_directories, vec!["shaders".to_string()]);
    }

    /// A project written before the directory lists existed must still load.
    #[test]
    fn reads_the_original_singular_path_keys() {
        let cfg: ProjectConfig = serde_json::from_str(
            r#"{ "schemaVersion":1, "name":"Old", "color":[1,0,0], "frameworkVersion":"0.0.1",
                 "paths": { "assetsDir": "content", "shadersDir": "glsl" } }"#,
        )
        .expect("old-style config should still parse");
        assert_eq!(cfg.paths.asset_directories, vec!["content".to_string()]);
        assert_eq!(cfg.paths.shader_directories, vec!["glsl".to_string()]);
    }
}

/// `features` in koral.json: kor::Feature names the runtime enables on the device.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Features {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub optional: Vec<String>,
}

impl Features {
    pub fn is_empty(&self) -> bool {
        self.required.is_empty() && self.optional.is_empty()
    }
}
