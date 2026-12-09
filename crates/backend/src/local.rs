use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use generate::instance::{InstanceGenerator, InstanceSpec, Loader};
use instance::{
    instance_metadata::{InstallCause, InstallParams, ResourceSyncMode},
    mod_sync::ModSyncSettings,
    storage::{
        InstanceHandle, InstanceStorage, InstanceUserSettings, LocalInstance,
        allocate_local_dir_name, save_instance_settings,
    },
    version_metadata::OsArch,
};
use launcher_bridge::{LocalLoader, ProgressUnit, SOCIETY_PROFILE_LABEL, TaskKind};
use url::Url;
use utils::{
    adaptive_download, files,
    paths::{DataDir, InstancesDir},
    progress::ProgressTracker,
};

use crate::{
    catalog::BackendCatalogEntry,
    install::{InstallOutput, install_game_files, resolve_java},
    tasks::InstanceTaskList,
};

pub(crate) mod society;

#[derive(Clone)]
pub(crate) struct CreateLocalParams {
    pub dir_name: String,
    pub minecraft_version: String,
    pub loader: LocalLoader,
    pub loader_version: Option<String>,
    pub install_mine_kiwi: bool,
}

pub(crate) struct CreateLocalRequest {
    pub handle: InstanceHandle,
    pub dir_name: String,
    pub minecraft_version: String,
    pub loader: LocalLoader,
    pub loader_version: Option<String>,
    pub install_mine_kiwi: bool,
    pub runtime: Option<InstanceUserSettings>,
    pub launcher_dir: PathBuf,
    pub client: reqwest::Client,
    pub frontend: launcher_bridge::FrontendSender,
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
    let data_dir = DataDir::new(request.launcher_dir.clone());
    let instance_dir = InstancesDir::root()
        .instance_dir(&request.dir_name)
        .with_data_dir(data_dir.clone());
    instance_dir.ensure_dir();

    let tasks = request.tasks.clone();

    let minecraft_version = request.minecraft_version.trim().to_owned();
    let generate_progress = tasks.task(
        TaskKind::Generate,
        ProgressUnit::Bytes,
        launcher_i18n::progress::fetching_minecraft_version(minecraft_version.clone()),
    );

    let work_dir = data_dir.as_path().to_path_buf();

    let result = InstanceGenerator {
        client: request.client.clone(),
        spec: InstanceSpec {
            id: request.dir_name.clone(),
            display_name: request
                .install_mine_kiwi
                .then(|| instance::localized::LocalizedString::Plain(SOCIETY_PROFILE_LABEL.into())),
            minecraft_version,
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
            default_xmx: request.install_mine_kiwi.then(|| "8G".into()),
        },
        remote_config: None,
    }
    .generate(&instance_dir, &work_dir, &OsArch::All, &generate_progress)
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
                launcher_i18n::progress::copying_game_libraries(),
            );
            files::copy_files_if_different(result.copy_tasks, copy_progress).await?;
        }

        if !request.install_mine_kiwi {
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
    let java_path = request
        .runtime
        .as_ref()
        .and_then(|settings| settings.java_path.as_deref());
    let (files_result, java_result) = tokio::join!(
        files_future,
        resolve_java(&request.client, &metadata, &data_dir, java_path, &tasks),
    );
    files_result?;
    let java = java_result?;
    if request.install_mine_kiwi {
        society::install(&instance_dir, &tasks, false).await?;
        metadata.save(&instance_dir).await?;
    }
    let mut settings = request.runtime.unwrap_or_default();
    settings.java_path = Some(java.path.to_string_lossy().into_owned());
    save_instance_settings(&instance_dir, &settings).await?;

    let instance = LocalInstance::new_local_with_handle(request.handle, request.dir_name);

    Ok(InstallOutput { instance, java })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "downloads Java, Minecraft, Forge and the complete Society client"]
    async fn installs_mine_kiwi_from_scratch() {
        let root = tempfile::tempdir().unwrap();
        let data_dir = DataDir::new(root.path().to_path_buf());
        let client = reqwest::Client::new();
        let (_, _, frontend, _frontend_receiver) = launcher_bridge::channel();
        let (events, _event_receiver) = tokio::sync::mpsc::unbounded_channel();
        let handle = InstanceHandle::local_new();
        let tasks = InstanceTaskList::new(handle.clone(), events);

        let java = utils::java::download_java(
            &client,
            "17",
            &data_dir,
            tasks.task(TaskKind::Download, ProgressUnit::Bytes, "Java 17"),
            None,
        )
        .await
        .unwrap();
        let settings = InstanceUserSettings {
            java_path: Some(java.path.to_string_lossy().into_owned()),
            ..Default::default()
        };
        let dir_name = "mine-kiwi-smoke";
        let output = create_local_instance(CreateLocalRequest {
            handle,
            dir_name: dir_name.into(),
            minecraft_version: "1.20.1".into(),
            loader: LocalLoader::Forge,
            loader_version: Some("47.4.0".into()),
            install_mine_kiwi: true,
            runtime: Some(settings),
            launcher_dir: root.path().to_path_buf(),
            client,
            frontend,
            tasks,
        })
        .await
        .unwrap();

        assert_eq!(output.java.path, java.path);
        let game = InstancesDir::root()
            .instance_dir(dir_name)
            .with_data_dir(data_dir)
            .minecraft_dir();
        assert!(game.join("config").is_dir());
        assert!(game.join("kubejs").is_dir());
        assert!(game.join("resourcepacks/sunlit_overrides.zip").is_file());
        assert!(game.join("servers.dat").is_file());
    }
}
