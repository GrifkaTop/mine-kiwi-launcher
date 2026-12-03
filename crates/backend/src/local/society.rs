use std::{collections::HashSet, path::Path};

use anyhow::{Context as _, ensure};
use launcher_bridge::{ProgressUnit, TaskKind};
use serde::Deserialize;
use url::Url;
use utils::{
    adaptive_download,
    files::{self, CheckTask, CopyTask},
    paths::InstanceDirFS,
    progress::ProgressTracker,
};

use crate::tasks::InstanceTaskList;

const ARCHIVE_URL: &str =
    "https://edge.forgecdn.net/files/9792/131/Society-Sunlit-Valley-4.2.2.zip";
const ARCHIVE_SHA1: &str = "45b1d94057fe259ee80e999a3f9341c92be06203";
const ARCHIVE_SIZE: u64 = 48_212_189;
const FILE_COUNT: usize = 364;
const FILES: &str = include_str!("society_4_2_2.json");

#[derive(Deserialize)]
struct PackFile {
    path: String,
    url: Url,
    sha1: String,
    size: u64,
}

fn check_list(game_dir: &Path, archive_path: &Path) -> anyhow::Result<Vec<CheckTask>> {
    let entries: Vec<PackFile> =
        serde_json::from_str(FILES).context("Список файлов Society 4.2.2")?;
    ensure!(
        entries.len() == FILE_COUNT,
        "Неполный список файлов Society 4.2.2."
    );
    let mut tasks = Vec::with_capacity(FILE_COUNT + 1);
    let mut seen = HashSet::new();
    for entry in entries {
        let (directory, filename) = entry
            .path
            .split_once('/')
            .context("Неверный путь в сборке.")?;
        ensure!(
            matches!(directory, "mods" | "resourcepacks" | "shaderpacks")
                && !matches!(filename, "" | "." | "..")
                && !filename.contains(['/', '\\', ':']),
            "Неверный путь в сборке: {}",
            entry.path
        );
        ensure!(
            seen.insert(entry.path.to_ascii_lowercase())
                && entry.url.scheme() == "https"
                && entry.url.host_str() == Some("edge.forgecdn.net")
                && entry.sha1.len() == 40
                && entry.sha1.bytes().all(|byte| byte.is_ascii_hexdigit())
                && entry.size > 0,
            "Некорректная запись в сборке: {}",
            entry.path
        );
        tasks.push(CheckTask {
            url: entry.url,
            remote_size: Some(entry.size),
            remote_sha1: Some(entry.sha1),
            path: game_dir.join(directory).join(filename),
        });
    }
    tasks.push(CheckTask {
        url: Url::parse(ARCHIVE_URL)?,
        remote_size: Some(ARCHIVE_SIZE),
        remote_sha1: Some(ARCHIVE_SHA1.into()),
        path: archive_path.to_path_buf(),
    });
    Ok(tasks)
}

pub(crate) async fn install(
    instance_dir: &InstanceDirFS,
    tasks: &InstanceTaskList,
    reset_configs: bool,
) -> anyhow::Result<()> {
    let game_dir = instance_dir.minecraft_dir();
    let staging = instance_dir.to_fs().join("society-download");
    let archive_path = staging.join("society-4.2.2.zip");
    let check = tasks.task(
        TaskKind::CheckFiles,
        ProgressUnit::Items,
        "Проверка файлов Society 4.2.2",
    );
    let download =
        files::get_download_tasks(check_list(&game_dir, &archive_path)?, check.clone()).await?;
    check.finish();
    if !download.is_empty() {
        let progress = tasks.task(
            TaskKind::Download,
            ProgressUnit::Bytes,
            "Скачивание модов и ресурсов Society 4.2.2",
        );
        adaptive_download::download_files(
            download,
            &instance_dir.data_dir().tmp_dir(),
            progress.clone(),
        )
        .await
        .context("Не удалось скачать сборку Society 4.2.2")?;
        progress.finish();

        let verify = tasks.task(
            TaskKind::CheckFiles,
            ProgressUnit::Items,
            "Проверка контрольных сумм Society 4.2.2",
        );
        let invalid =
            files::get_download_tasks(check_list(&game_dir, &archive_path)?, verify.clone())
                .await?;
        verify.finish();
        if let Some(first) = invalid.first() {
            anyhow::bail!(
                "Проверку скачанных файлов не прошли {} файлов. Первый файл: {}. Нажмите «Повторить».",
                invalid.len(),
                first.path.file_name().unwrap_or_default().to_string_lossy()
            );
        }
    }

    let extract = tasks.task(
        TaskKind::Extract,
        ProgressUnit::Items,
        "Распаковка настроек Society",
    );
    extract.set_length(1);
    files::extract_zip(&archive_path, &staging, false).await?;
    extract.inc(1);
    extract.finish();

    let copy = tasks.task(
        TaskKind::Copy,
        ProgressUnit::Items,
        "Установка настроек Society",
    );
    install_overrides(&staging.join("overrides"), &game_dir, copy, reset_configs).await?;
    add_default_server(&game_dir).await?;

    if let Err(error) = tokio::fs::remove_dir_all(&staging).await {
        log::warn!(
            "Failed to clean up Society archive in {}: {error}",
            staging.display()
        );
    }
    Ok(())
}

async fn install_overrides(
    overrides: &Path,
    game_dir: &Path,
    progress: impl ProgressTracker,
    reset_configs: bool,
) -> anyhow::Result<()> {
    let source_files = files::get_files_in_dir(overrides).await?;
    ensure!(
        !source_files.is_empty(),
        "В архиве Society отсутствуют настройки сборки."
    );
    let mut copy = Vec::new();
    for source in source_files {
        let path = source.strip_prefix(overrides)?;
        let target = game_dir.join(path);
        let is_config = path.starts_with("config")
            || path.starts_with("defaultconfigs")
            || path.starts_with("configureddefaults")
            || target.extension().is_some_and(|ext| ext == "txt")
                && path.starts_with("shaderpacks");
        if reset_configs || !is_config || !tokio::fs::try_exists(&target).await? {
            copy.push(CopyTask { source, target });
        }
    }
    files::copy_files_if_different(copy, progress).await?;
    Ok(())
}

async fn add_default_server(game_dir: &Path) -> anyhow::Result<()> {
    let server_list = game_dir.join("servers.dat");
    if !tokio::fs::try_exists(&server_list).await? {
        files::write_file_atomic(&server_list, mine_kiwi_servers_nbt()).await?;
    }
    Ok(())
}

fn mine_kiwi_servers_nbt() -> Vec<u8> {
    fn write_string(nbt: &mut Vec<u8>, value: &str) {
        nbt.extend((value.len() as u16).to_be_bytes());
        nbt.extend(value.as_bytes());
    }

    let mut nbt = vec![10, 0, 0, 9];
    write_string(&mut nbt, "servers");
    nbt.extend([10, 0, 0, 0, 1]);
    for (name, value) in [("name", "Mine Kiwi"), ("ip", "95.165.82.60:8080")] {
        nbt.push(8);
        write_string(&mut nbt, name);
        write_string(&mut nbt, value);
    }
    nbt.extend([0, 0]);
    nbt
}

#[cfg(test)]
mod tests {
    use super::*;
    use instance::storage::InstanceHandle;
    use utils::paths::{DataDir, InstancesDir};

    #[test]
    fn downloads_have_unique_targets_and_include_mods_textures_and_shaders() {
        let game = Path::new("game");
        let archive = Path::new("scratch").join("society.zip");
        let files = check_list(game, &archive).unwrap();
        assert_eq!(files.len(), 365);
        assert_eq!(
            files
                .iter()
                .filter(|file| file.path.starts_with(game.join("mods")))
                .count(),
            348
        );
        assert_eq!(
            files
                .iter()
                .filter(|file| file.path.starts_with(game.join("resourcepacks")))
                .count(),
            15
        );
        assert_eq!(
            files
                .iter()
                .filter(|file| file.path.starts_with(game.join("shaderpacks")))
                .count(),
            1
        );
        assert_eq!(files.last().unwrap().path, archive);
    }

    #[tokio::test]
    async fn adds_server_only_to_a_new_server_list() {
        let game = tempfile::tempdir().unwrap();
        add_default_server(game.path()).await.unwrap();
        let path = game.path().join("servers.dat");
        let nbt = tokio::fs::read(&path).await.unwrap();
        assert!(nbt.starts_with(b"\x0a\x00\x00\x09\x00\x07servers\x0a\x00\x00\x00\x01"));
        assert!(nbt.windows(17).any(|window| window == b"95.165.82.60:8080"));
        tokio::fs::write(&path, b"existing list").await.unwrap();
        add_default_server(game.path()).await.unwrap();
        assert_eq!(tokio::fs::read(path).await.unwrap(), b"existing list");
    }

    #[tokio::test]
    #[ignore = "downloads the complete Society client pack from CurseForge"]
    async fn installs_the_complete_pack_from_its_published_files() {
        let root = tempfile::tempdir().unwrap();
        let instance = InstancesDir::root()
            .instance_dir("society-smoke")
            .with_data_dir(DataDir::new(root.path().to_path_buf()));
        let (events, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let tasks = InstanceTaskList::new(InstanceHandle::local_new(), events);
        install(&instance, &tasks, false).await.unwrap();

        let game = instance.minecraft_dir();
        assert!(game.join("config").is_dir());
        assert!(game.join("kubejs").is_dir());
        assert!(game.join("resourcepacks/sunlit_overrides.zip").is_file());
        assert!(game.join("servers.dat").is_file());
        assert!(!instance.to_fs().join("society-download").exists());
    }
}
