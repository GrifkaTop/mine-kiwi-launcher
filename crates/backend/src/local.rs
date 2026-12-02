use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use generate::instance::{InstanceGenerator, InstanceSpec, Loader};
use instance::{
    instance_metadata::{InstallCause, InstallParams, ResourceSyncMode},
    mod_sync::ModSyncSettings,
    storage::{InstanceHandle, InstanceStorage, LocalInstance, allocate_local_dir_name},
    version_metadata::OsArch,
};
use launcher_bridge::{LocalLoader, ProgressUnit, TaskKind};
use tokio::sync::mpsc;
use url::Url;
use utils::{
    adaptive_download, files,
    paths::{DataDir, InstancesDir},
    progress::ProgressTracker,
};

use crate::{
    BackendEvent,
    catalog::BackendCatalogEntry,
    install::{InstallOutput, install_game_files, persist_java_installation, resolve_java},
    tasks::InstanceTaskList,
};

#[derive(Clone)]
pub(crate) struct CreateLocalParams {
    pub dir_name: String,
    pub minecraft_version: String,
    pub loader: LocalLoader,
    pub loader_version: Option<String>,
    pub mine_kiwi_source: Option<PathBuf>,
}

pub(crate) struct CreateLocalRequest {
    pub handle: InstanceHandle,
    pub dir_name: String,
    pub minecraft_version: String,
    pub loader: LocalLoader,
    pub loader_version: Option<String>,
    pub mine_kiwi_source: Option<PathBuf>,
    pub launcher_dir: PathBuf,
    pub client: reqwest::Client,
    pub frontend: launcher_bridge::FrontendSender,
    pub internal: mpsc::UnboundedSender<BackendEvent>,
    pub tasks: InstanceTaskList,
}

pub(crate) fn validate_create_local(
    display_name: &str,
    loader: LocalLoader,
    loader_version: &Option<String>,
    storage: &InstanceStorage,
    catalogs: &HashMap<Url, BackendCatalogEntry>,
) -> Result<String, Arc<str>> {
    let name = display_name.trim();
    if name.is_empty() {
        return Err(Arc::from(
            launcher_i18n::notifications::local_instance_name_empty(),
        ));
    }

    let mut taken = storage
        .iter()
        .map(|instance| instance.dir_name.as_str())
        .collect::<HashSet<_>>();
    for state in catalogs.values() {
        let Some(manifest) = state.manifest() else {
            continue;
        };
        for entry in &manifest.instances {
            taken.insert(entry.id.as_str());
        }
    }
    let dir_name = allocate_local_dir_name(&taken, name);

    match loader {
        LocalLoader::Vanilla | LocalLoader::Fabric => {}
        LocalLoader::Forge | LocalLoader::Neoforge => {
            if loader_version
                .as_ref()
                .is_none_or(|version| version.trim().is_empty())
            {
                return Err(Arc::from(
                    launcher_i18n::notifications::local_instance_loader_version_required(),
                ));
            }
        }
    }

    Ok(dir_name)
}

fn map_loader(loader: LocalLoader) -> Loader {
    match loader {
        LocalLoader::Vanilla => Loader::Vanilla,
        LocalLoader::Fabric => Loader::Fabric,
        LocalLoader::Forge => Loader::Forge,
        LocalLoader::Neoforge => Loader::Neoforge,
    }
}

pub(crate) async fn create_local_instance(
    request: CreateLocalRequest,
) -> Result<InstallOutput, Arc<str>> {
    create_local_instance_inner(request)
        .await
        .map_err(|err| Arc::<str>::from(format!("{err:#}")))
}

async fn create_local_instance_inner(request: CreateLocalRequest) -> anyhow::Result<InstallOutput> {
    if let Some(source) = &request.mine_kiwi_source {
        check_mine_kiwi_source(source).await?;
    }
    let data_dir = DataDir::new(request.launcher_dir.clone());
    let instance_dir = InstancesDir::root()
        .instance_dir(&request.dir_name)
        .with_data_dir(data_dir.clone());
    instance_dir.ensure_dir();

    let internal = request.internal.clone();
    let tasks = request.tasks.clone();

    let generate_progress = tasks.task(
        TaskKind::Generate,
        ProgressUnit::Items,
        launcher_i18n::progress::generating_local_instance(),
    );

    let work_dir = data_dir.as_path().to_path_buf();

    let result = InstanceGenerator {
        client: request.client.clone(),
        spec: InstanceSpec {
            id: request.dir_name.clone(),
            display_name: request.mine_kiwi_source.as_ref().map(|_| {
                instance::localized::LocalizedString::Plain("Society: Sunlit Valley 4.2.2".into())
            }),
            minecraft_version: request.minecraft_version.trim().to_string(),
            mod_loader: map_loader(request.loader),
            loader_version: request
                .loader_version
                .as_ref()
                .map(|version| version.trim().to_string())
                .filter(|version| !version.is_empty()),
            source_root: None,
            content_rules: vec![],
            mod_sync: ModSyncSettings::default(),
            os_specific_mods: Default::default(),
            resource_sync: ResourceSyncMode::default(),
            auth_backend: None,
            default_xmx: request.mine_kiwi_source.as_ref().map(|_| "8G".into()),
        },
        remote_config: None,
    }
    .generate(&instance_dir, &work_dir, &OsArch::All)
    .await?;

    generate_progress.finish();

    let instance_name = request.dir_name.clone();
    log::info!(
        "Starting local create for instance '{}' (handle {})",
        instance_name,
        request.handle
    );

    let metadata = result.metadata;

    let files_future = async {
        let check_progress = tasks.task(
            TaskKind::CheckFiles,
            ProgressUnit::Items,
            launcher_i18n::progress::checking_install_files(),
        );
        let check_count = result.check_tasks.len();
        log::info!("local create for instance '{instance_name}': {check_count} check task(s)");
        files::log_check_tasks("local create", &instance_name, &result.check_tasks);
        let download_tasks =
            files::get_download_tasks(result.check_tasks, check_progress.clone()).await?;
        files::log_download_tasks("local create", &instance_name, check_count, &download_tasks);
        check_progress.finish();

        if !download_tasks.is_empty() {
            let unit = match files::total_download_size(&download_tasks) {
                Some(_) => ProgressUnit::Bytes,
                None => ProgressUnit::Items,
            };
            let download_progress = tasks.task(
                TaskKind::Download,
                unit,
                launcher_i18n::progress::downloading_install_files(),
            );
            adaptive_download::download_files(
                download_tasks,
                &data_dir.tmp_dir(),
                download_progress.clone(),
            )
            .await?;
            download_progress.finish();
        }

        if !result.copy_tasks.is_empty() {
            files::log_copy_tasks("local create", &instance_name, &result.copy_tasks);
            let copy_progress = tasks.task(
                TaskKind::Copy,
                ProgressUnit::Items,
                launcher_i18n::progress::copying_files(),
            );
            files::copy_files_if_different(result.copy_tasks, copy_progress).await?;
        }

        if request.mine_kiwi_source.is_none() {
            metadata.save(&instance_dir).await?;
        }

        install_game_files(
            &request.client,
            &metadata,
            &InstallParams {
                instance_dir: instance_dir.clone(),
                cause: InstallCause::Update,
                force_overwrite: false,
                previous_mod_entries: Vec::new(),
                previous_content_rules: Vec::new(),
                optional_sets_enabled: HashMap::new(),
            },
            &tasks,
            &request.frontend,
        )
        .await
    };
    let (files_result, java_result) = tokio::join!(
        files_future,
        resolve_java(&request.client, &metadata, &data_dir, None, &tasks),
    );
    files_result?;
    let java = java_result?;
    if let Some(source) = request.mine_kiwi_source {
        let destination = instance_dir.minecraft_dir();
        import_mine_kiwi(&source, &destination).await?;
        metadata.save(&instance_dir).await?;
    }
    persist_java_installation(request.handle.clone(), &java, &internal);

    let instance = LocalInstance::new_local_with_handle(request.handle, request.dir_name);

    Ok(InstallOutput { instance, java })
}

const PACK_DIRECTORIES: &[&str] = &[
    "mods",
    "config",
    "configureddefaults",
    "defaultconfigs",
    "kubejs",
    "patchouli_books",
    "resourcepacks",
    "shaderpacks",
];

async fn check_mine_kiwi_source(source: &Path) -> anyhow::Result<()> {
    let profile = source.join("minecraftinstance.json");
    let data = tokio::fs::read(&profile)
        .await
        .map_err(|_| anyhow::anyhow!("Выберите папку установленной сборки CurseForge. В ней должен быть файл minecraftinstance.json."))?;
    let profile: serde_json::Value =
        serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data))?;
    if !is_sunlit_profile(&profile) {
        anyhow::bail!(
            "В CurseForge нужна клиентская версия Society: Sunlit Valley 4.2.2 (файл 9792131)."
        );
    }
    let mods = source.join("mods");
    if !mods.is_dir()
        || !source.join("kubejs").is_dir()
        || tokio::fs::read_dir(mods)
            .await?
            .next_entry()
            .await?
            .is_none()
    {
        anyhow::bail!(
            "Дождитесь окончания установки сборки в CurseForge. Папки mods и kubejs должны существовать."
        );
    }
    Ok(())
}

fn is_sunlit_profile(profile: &serde_json::Value) -> bool {
    fn matches_pack(record: &serde_json::Value) -> bool {
        let Some(fields) = record.as_object() else {
            return false;
        };
        fields.iter().any(|(key, value)| {
            (key.eq_ignore_ascii_case("fileid") || key.eq_ignore_ascii_case("installedfileid"))
                && value.as_u64() == Some(9_792_131)
        })
    }

    matches_pack(profile)
        || profile.get("installedModpack").is_some_and(|pack| {
            matches_pack(pack) || pack.get("installedFile").is_some_and(matches_pack)
        })
}

async fn import_mine_kiwi(source: &Path, destination: &Path) -> anyhow::Result<()> {
    let mut directories = Vec::new();
    for folder in PACK_DIRECTORIES {
        let source_folder = source.join(folder);
        if source_folder.is_dir() {
            directories.push((source_folder, destination.join(folder)));
        }
    }

    while let Some((source, destination)) = directories.pop() {
        if !tokio::fs::symlink_metadata(&source)
            .await?
            .file_type()
            .is_dir()
        {
            continue;
        }
        tokio::fs::create_dir_all(&destination).await?;
        let mut entries = tokio::fs::read_dir(source).await?;
        while let Some(entry) = entries.next_entry().await? {
            let file_type = entry.file_type().await?;
            let destination = destination.join(entry.file_name());
            if file_type.is_file() {
                tokio::fs::copy(entry.path(), destination).await?;
            } else if file_type.is_dir() {
                directories.push((entry.path(), destination));
            }
        }
    }
    tokio::fs::create_dir_all(destination).await?;
    let server_list = destination.join("servers.dat");
    if !server_list.exists() {
        files::write_file_atomic(&server_list, &mine_kiwi_servers_nbt()).await?;
    }
    Ok(())
}

fn mine_kiwi_servers_nbt() -> Vec<u8> {
    fn write_string(nbt: &mut Vec<u8>, value: &str) {
        nbt.extend((value.len() as u16).to_be_bytes());
        nbt.extend(value.as_bytes());
    }

    let mut nbt = vec![10, 0, 0, 9]; // unnamed root compound, then a named list
    write_string(&mut nbt, "servers");
    nbt.extend([10, 0, 0, 0, 1]); // list of one compound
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
    use serde_json::json;

    #[test]
    fn identifies_the_pinned_client_file() {
        assert!(is_sunlit_profile(
            &json!({"projectID":1093382,"fileID":9792131})
        ));
        assert!(is_sunlit_profile(
            &json!({"installedModpack":{"fileId":9792131}})
        ));
        assert!(!is_sunlit_profile(&json!({"fileID":9820420})));
        assert!(!is_sunlit_profile(&json!({"installedModpack":null})));
    }

    #[tokio::test]
    async fn imports_pack_and_preserves_existing_server_list() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("curseforge");
        let destination = root.path().join("mine-kiwi");
        for directory in ["mods", "kubejs/server_scripts", "saves/world"] {
            std::fs::create_dir_all(source.join(directory)).unwrap();
        }
        std::fs::write(source.join("mods/sample.jar"), b"sample").unwrap();
        std::fs::write(
            source.join("minecraftinstance.json"),
            br#"{"fileID":9792131}"#,
        )
        .unwrap();
        std::fs::write(source.join("kubejs/server_scripts/sample.js"), b"sample").unwrap();
        check_mine_kiwi_source(&source).await.unwrap();

        import_mine_kiwi(&source, &destination).await.unwrap();
        assert_eq!(
            std::fs::read(destination.join("mods/sample.jar")).unwrap(),
            b"sample"
        );
        assert!(
            destination
                .join("kubejs/server_scripts/sample.js")
                .is_file()
        );
        assert!(!destination.join("saves").exists());
        assert!(!destination.join("minecraftinstance.json").exists());

        let server_list = destination.join("servers.dat");
        let nbt = std::fs::read(&server_list).unwrap();
        assert!(nbt.starts_with(b"\x0a\x00\x00\x09\x00\x07servers\x0a\x00\x00\x00\x01"));
        assert!(nbt.windows(17).any(|window| window == b"95.165.82.60:8080"));
        std::fs::write(&server_list, b"existing list").unwrap();
        import_mine_kiwi(&source, &destination).await.unwrap();
        assert_eq!(std::fs::read(server_list).unwrap(), b"existing list");
    }
}
