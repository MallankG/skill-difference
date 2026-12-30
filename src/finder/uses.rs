//! Finds out what a project is made with, by looking at a few well-known files.
//! Reads them only, and never runs anything.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::files;

const MAX_BYTES: u64 = 512 * 1024;
const MAX_SUBFOLDERS: usize = 40;
/// More would be a long list of things the person knows already.
const MAX_USES: usize = 6;
const SKIPPED: [&str; 7] = ["node_modules", "target", "dist", "build", "vendor", "venv", "Pods"];

/// Something the project uses, such as React.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Use {
    pub name: String,
    /// What to search for.
    pub search: String,
    /// The file that says so, inside the project.
    pub file: String,
}

/// Where a tool leaves its mark.
enum Mark {
    /// A package in `package.json`. With `*` at the end, any that starts so.
    Npm(&'static str),
    /// A package in one of the files Python projects have.
    Python(&'static str),
    /// A file or folder with this name. With `*` in front, any that ends so.
    File(&'static str),
}

use Mark::{File as Named, Npm, Python};

/// The most special things come first, because the list is cut.
const KNOWN: &[(&str, &str, &[Mark])] = &[
    ("Next.js", "nextjs", &[Npm("next")]),
    ("Expo", "expo", &[Npm("expo")]),
    ("React Native", "react native", &[Npm("react-native")]),
    ("Remotion", "remotion", &[Npm("remotion")]),
    ("Three.js", "threejs", &[Npm("three")]),
    ("Svelte", "svelte", &[Npm("svelte")]),
    ("Nuxt", "nuxt", &[Npm("nuxt")]),
    ("Vue", "vue", &[Npm("vue")]),
    ("Angular", "angular", &[Npm("@angular/core")]),
    ("Astro", "astro", &[Npm("astro")]),
    ("React", "react", &[Npm("react")]),
    ("Django", "django", &[Python("django"), Named("manage.py")]),
    ("FastAPI", "fastapi", &[Python("fastapi")]),
    ("Flask", "flask", &[Python("flask")]),
    ("Machine learning", "pytorch", &[Python("torch"), Python("transformers")]),
    ("Data analysis", "pandas", &[Python("pandas"), Python("polars")]),
    ("Jupyter", "jupyter", &[Python("jupyter"), Named("*.ipynb")]),
    ("Flutter", "flutter", &[Named("pubspec.yaml")]),
    ("Swift", "swiftui", &[Named("Package.swift"), Named("*.xcodeproj")]),
    ("Android", "android", &[Named("AndroidManifest.xml"), Named("settings.gradle.kts")]),
    ("Rails", "rails", &[Named("config.ru")]),
    ("Laravel", "laravel", &[Named("artisan")]),
    ("Unity", "unity", &[Named("ProjectSettings")]),
    ("Godot", "godot", &[Named("project.godot")]),
    ("Rust", "rust", &[Named("Cargo.toml")]),
    ("Go", "golang", &[Named("go.mod")]),
    (".NET", "dotnet", &[Named("*.csproj"), Named("*.sln")]),
    ("Java", "java", &[Named("pom.xml"), Named("build.gradle")]),
    ("Supabase", "supabase", &[Npm("@supabase/*"), Python("supabase"), Named("supabase")]),
    ("Prisma", "prisma", &[Npm("prisma"), Npm("@prisma/client")]),
    ("Stripe", "stripe", &[Npm("stripe"), Npm("@stripe/*"), Python("stripe")]),
    ("Claude API", "claude api", &[Npm("@anthropic-ai/*"), Python("anthropic")]),
    ("AI SDK", "ai sdk", &[Npm("ai")]),
    ("Tailwind CSS", "tailwind", &[Npm("tailwindcss"), Named("tailwind.config.js")]),
    ("shadcn/ui", "shadcn", &[Named("components.json")]),
    ("Playwright", "playwright", &[Npm("@playwright/test"), Python("playwright")]),
    ("Terraform", "terraform", &[Named("*.tf")]),
    ("Cloudflare", "cloudflare", &[Named("wrangler.toml"), Named("wrangler.jsonc")]),
    (
        "Docker",
        "docker",
        &[Named("Dockerfile"), Named("compose.yaml"), Named("docker-compose.yml")],
    ),
    ("LaTeX", "latex", &[Named("*.tex")]),
    ("Obsidian", "obsidian", &[Named(".obsidian")]),
    ("TypeScript", "typescript", &[Named("tsconfig.json")]),
    ("Python", "python", &[Named("pyproject.toml"), Named("requirements.txt")]),
];

/// The files and packages in one folder.
struct Folder {
    /// Such as `web/`, or nothing for the project itself.
    prefix: String,
    names: Vec<String>,
    npm: Vec<String>,
    /// Packages of Python, with the file that names them.
    python: Vec<(String, &'static str)>,
}

/// What the project uses, the most special things first. Projects often keep
/// their parts in subfolders, so the first level is read too.
pub fn read(project: &Path) -> Vec<Use> {
    let mut folders = vec![Folder::read(project, String::new())];
    let below: Vec<PathBuf> = files::entries(project).unwrap_or_default();
    for path in below.into_iter().filter(|path| path.is_dir() && !files::is_link(path)) {
        let name = name_of(&path);
        if !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) {
            folders.push(Folder::read(&path, format!("{name}/")));
        }
        if folders.len() > MAX_SUBFOLDERS {
            break;
        }
    }

    let mut uses = Vec::new();
    for (name, search, marks) in KNOWN {
        let file = folders.iter().find_map(|folder| {
            marks.iter().find_map(|mark| folder.find(mark)).map(|file| (folder, file))
        });
        if let Some((folder, file)) = file {
            uses.push(Use {
                name: (*name).to_string(),
                search: (*search).to_string(),
                file: format!("{}{file}", folder.prefix),
            });
        }
    }
    drop_parts(&mut uses);
    uses.truncate(MAX_USES);
    uses
}

/// Nobody with a Next.js project needs to be told that it uses React.
fn drop_parts(uses: &mut Vec<Use>) {
    let has = |name: &str| uses.iter().any(|one| one.name == name);
    let mut parts = Vec::new();
    if has("Expo") {
        parts.push("React Native");
    }
    if has("Expo") || has("React Native") {
        parts.push("React");
    }
    if has("Nuxt") {
        parts.push("Vue");
    }
    if ["Django", "FastAPI", "Flask", "Machine learning", "Data analysis"].into_iter().any(has) {
        parts.push("Python");
    }
    uses.retain(|one| !parts.contains(&one.name.as_str()));
}

impl Folder {
    fn read(folder: &Path, prefix: String) -> Self {
        let names: Vec<String> =
            files::entries(folder).unwrap_or_default().iter().map(|path| name_of(path)).collect();
        let mut python = Vec::new();
        for file in ["pyproject.toml", "requirements.txt", "Pipfile"] {
            if names.iter().any(|name| name == file) {
                let packages = python_packages(&text(&folder.join(file)));
                python.extend(packages.into_iter().map(|package| (package, file)));
            }
        }
        let npm = npm_packages(&text(&folder.join("package.json")));
        Self { prefix, names, npm, python }
    }

    /// The file that has the mark.
    fn find(&self, mark: &Mark) -> Option<String> {
        match mark {
            Npm(package) => {
                let is_it = |name: &String| match package.strip_suffix('*') {
                    Some(start) => name.starts_with(start),
                    None => name == package,
                };
                self.npm.iter().any(is_it).then(|| "package.json".to_string())
            }
            Python(package) => self
                .python
                .iter()
                .find(|(name, _)| name == package)
                .map(|(_, file)| (*file).to_string()),
            Named(file) => {
                let is_it = |name: &&String| match file.strip_prefix('*') {
                    Some(end) => name.len() > end.len() && name.ends_with(end),
                    None => name == file,
                };
                self.names.iter().find(is_it).cloned()
            }
        }
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Nothing when the file is missing, strange or a link: a link could lead
/// anywhere.
fn text(path: &Path) -> String {
    let mut bytes = Vec::new();
    if path.is_file()
        && !files::is_link(path)
        && let Ok(file) = File::open(path)
    {
        let _ = file.take(MAX_BYTES).read_to_end(&mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn npm_packages(text: &str) -> Vec<String> {
    let Ok(package) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    ["dependencies", "devDependencies"]
        .iter()
        .filter_map(|key| package.get(key)?.as_object())
        .flat_map(|packages| packages.keys().cloned())
        .collect()
}

/// The first word of every line and every quoted text. That is enough for the
/// packages in `KNOWN`, without a reader for each format.
fn python_packages(text: &str) -> Vec<String> {
    let mut packages = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.starts_with('#')) {
        let quoted = line.split(['"', '\'']).skip(1).step_by(2);
        for part in std::iter::once(line).chain(quoted) {
            let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
            let end = part.find(|c| !is_name(c)).unwrap_or(part.len());
            if end > 0 {
                packages.push(part[..end].to_lowercase());
            }
        }
    }
    packages
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn project(files: &[(&str, &str)]) -> Vec<String> {
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        read(folder.path()).into_iter().map(|one| format!("{} {}", one.name, one.file)).collect()
    }

    #[test]
    fn reads_the_packages_of_a_web_project() {
        let package = r#"{"dependencies":{"react":"19","next":"16","@supabase/ssr":"1"},
            "devDependencies":{"tailwindcss":"4"}}"#;
        assert_eq!(
            project(&[("package.json", package), ("tsconfig.json", "{}")]),
            [
                "Next.js package.json",
                "React package.json",
                "Supabase package.json",
                "Tailwind CSS package.json",
                "TypeScript tsconfig.json"
            ]
        );
    }

    #[test]
    fn looks_one_folder_deeper_but_not_in_downloaded_code() {
        let found = project(&[
            ("web/package.json", r#"{"dependencies":{"expo":"1","react":"1","react-native":"1"}}"#),
            ("api/pyproject.toml", "[project]\ndependencies = [\"fastapi>=0.1\", 'stripe']\n"),
            ("node_modules/package.json", r#"{"dependencies":{"vue":"1"}}"#),
            ("Main.tex", ""),
        ]);
        assert_eq!(
            found,
            [
                "Expo web/package.json",
                "FastAPI api/pyproject.toml",
                "Stripe api/pyproject.toml",
                "LaTeX Main.tex"
            ]
        );
    }

    #[test]
    fn strange_files_are_no_problem() {
        assert!(project(&[("package.json", "{ not json"), ("readme.md", "react")]).is_empty());
        assert_eq!(
            project(&[("requirements.txt", "# flask\nDjango==5\n")]),
            ["Django requirements.txt"]
        );
    }
}
