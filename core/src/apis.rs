//! The services on the internet, or on a server of the user, that the user has a key for.

use crate::credentials::{pasted_key, OPENALEX_ACCOUNT, SEMANTIC_SCHOLAR_ACCOUNT};
use crate::error::CoreError;
use crate::facade::Core;
use crate::secret::Secret;
use crate::settings::{read_rows, validate_base_url, SettingsPatch, DEFAULT_OPENALEX_BASE_URL};
use crate::util::new_id;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

const APIS: &str = "apis";
const TASKS: &str = "task_apis";
const INSTRUCTION: &str = "translation_instruction";
/// What earlier versions kept the service of the translation in.
const BEFORE: &str = "translation_service";

pub(crate) const COMPLETIONS: &str = "/chat/completions";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiKind {
    Openai,
    Claude,
    Gemini,
    /// A server at an address of the user that answers as OpenAI's chat completions do, which most
    /// programs that run models offer.
    OpenaiCompatible,
    Deepl,
    Google,
    Papago,
    Openalex,
    SemanticScholar,
}

/// What a model on this machine does, and an API can do in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    Translation,
    Formulas,
    Meanings,
    Scans,
}

impl ApiKind {
    const ALL: [ApiKind; 9] = [
        ApiKind::Openai,
        ApiKind::Claude,
        ApiKind::Gemini,
        ApiKind::OpenaiCompatible,
        ApiKind::Deepl,
        ApiKind::Google,
        ApiKind::Papago,
        ApiKind::Openalex,
        ApiKind::SemanticScholar,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            ApiKind::Openai => "OpenAI",
            ApiKind::Claude => "Claude",
            ApiKind::Gemini => "Gemini",
            ApiKind::OpenaiCompatible => "OpenAI Compatible",
            ApiKind::Deepl => "DeepL",
            ApiKind::Google => "Google",
            ApiKind::Papago => "Papago",
            ApiKind::Openalex => "OpenAlex",
            ApiKind::SemanticScholar => "Semantic Scholar",
        }
    }

    pub(crate) fn has_models(self) -> bool {
        matches!(
            self,
            ApiKind::Openai | ApiKind::Claude | ApiKind::Gemini | ApiKind::OpenaiCompatible
        )
    }

    fn tasks(self) -> &'static [Task] {
        match self {
            ApiKind::Openai | ApiKind::Gemini | ApiKind::OpenaiCompatible => &[
                Task::Translation,
                Task::Formulas,
                Task::Meanings,
                Task::Scans,
            ],
            // It has no embeddings.
            ApiKind::Claude => &[Task::Translation, Task::Formulas, Task::Scans],
            ApiKind::Deepl | ApiKind::Google | ApiKind::Papago => &[Task::Translation],
            ApiKind::Openalex | ApiKind::SemanticScholar => &[],
        }
    }

    /// The one that the requests are made for the best.
    pub(crate) fn default_model(self) -> Option<&'static str> {
        match self {
            ApiKind::Claude => Some("claude-opus-5-6"),
            ApiKind::Openai => Some("gpt-6.1-terra"),
            ApiKind::Gemini => Some("gemini-3.5-flash-lite"),
            _ => None,
        }
    }

    /// The id of the only one of its kind, or of the one that an earlier version kept. Its key has
    /// this name in the keychain too.
    fn first_id(self) -> &'static str {
        match self {
            ApiKind::Openai => "openai",
            ApiKind::Claude => "claude",
            ApiKind::Gemini => "gemini",
            ApiKind::OpenaiCompatible => "translation_endpoint",
            ApiKind::Deepl => "deepl",
            ApiKind::Google => "google_translation",
            ApiKind::Papago => "papago",
            ApiKind::Openalex => OPENALEX_ACCOUNT,
            ApiKind::SemanticScholar => SEMANTIC_SCHOLAR_ACCOUNT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Api {
    pub id: String,
    pub kind: ApiKind,
    pub name: String,
    /// `None` where it cannot be changed.
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub has_key: bool,
    /// What it can be chosen for.
    pub tasks: Vec<Task>,
    /// The length of its vectors, known once it has read a page for the search by meaning.
    pub dimensions: Option<i64>,
}

/// An API as the user has filled it in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ApiDraft {
    /// `None` for a new one.
    pub id: Option<String>,
    pub kind: ApiKind,
    pub name: String,
    pub base_url: Option<String>,
    pub model: Option<String>,
}

/// Papago has an id and a secret, all others one key. What is left out stays as it is.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct ApiKeys {
    pub key: Option<String>,
    pub id: Option<String>,
    pub secret: Option<String>,
}

/// What the library keeps of an API. The base URL of OpenAlex is a setting of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub id: String,
    pub kind: ApiKind,
    name: String,
    pub base_url: Option<String>,
    pub model: Option<String>,
    /// What its model was able to do when it was asked, `None` when nobody has asked.
    #[serde(default)]
    able: Option<Able>,
}

/// No service tells of its models in one way whether they write or give vectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Able {
    pub writes: bool,
    pub gives_vectors: bool,
}

impl Kept {
    fn tasks(&self) -> Vec<Task> {
        let mut tasks = self.kind.tasks().to_vec();
        if let Some(able) = self.able {
            tasks.retain(|task| match task {
                Task::Meanings => able.gives_vectors,
                _ => able.writes,
            });
        }
        tasks
    }

    /// The model with the service that has it, which is the same for two APIs that ask the same.
    pub fn model_name(&self) -> String {
        let at = self.base_url.as_deref().unwrap_or(self.kind.name());
        format!("{at}/{}", self.model.as_deref().unwrap_or_default())
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Before {
    service: Option<String>,
    models: BTreeMap<String, String>,
    instruction: String,
    endpoint: String,
}

impl Before {
    fn name_of(kind: ApiKind) -> &'static str {
        match kind {
            ApiKind::OpenaiCompatible => "endpoint",
            ApiKind::Google => "google",
            kind => kind.first_id(),
        }
    }
}

/// The keys of an API that is asked.
pub(crate) struct Keys {
    /// Empty for a server that takes none.
    pub key: Secret<String>,
    /// Of Papago.
    pub id: Option<Secret<String>>,
}

pub struct Apis<'a> {
    pub(crate) core: &'a Core,
}

impl Core {
    pub fn apis(&self) -> Apis<'_> {
        Apis { core: self }
    }
}

/// Where the keys of an API are in the keychain, the one that is asked for first.
fn accounts(kind: ApiKind, id: &str) -> Vec<String> {
    match kind {
        ApiKind::Papago => vec![format!("{id}_secret"), format!("{id}_id")],
        _ => vec![id.to_owned()],
    }
}

fn trimmed(value: &Option<String>) -> Option<String> {
    let value = value.as_deref().unwrap_or_default().trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Without the part that the app adds itself, which a user may have copied too.
fn address(value: &str) -> Result<String, CoreError> {
    let value = value.trim().trim_end_matches('/');
    validate_base_url(
        value.strip_suffix(COMPLETIONS).unwrap_or(value),
        "the base URL",
    )
}

impl Apis<'_> {
    /// The ones the user has added, in the order they were.
    pub async fn all(&self) -> Result<Vec<Api>, CoreError> {
        let openalex = self.core.settings().get().await?.openalex_base_url;
        let mut all = Vec::new();
        for kept in self.kept().await? {
            let dimensions = match kept.kind.tasks().contains(&Task::Meanings) {
                true => self.core.meanings().length_of(&kept.model_name()).await?,
                false => None,
            };
            all.push(Api {
                tasks: kept.tasks(),
                dimensions,
                has_key: self.has_keys(kept.kind, &kept.id)?,
                base_url: match kept.base_url {
                    Some(own) => Some(own),
                    None => self.base_url(kept.kind, &kept.id, &openalex)?,
                },
                id: kept.id,
                kind: kept.kind,
                name: kept.name,
                model: kept.model,
            });
        }
        Ok(all)
    }

    /// Where each kind is asked, before one is added. `None` when the user has to say it.
    pub async fn base_urls(&self) -> Result<HashMap<ApiKind, Option<String>>, CoreError> {
        let openalex = self.core.settings().get().await?.openalex_base_url;
        let of = |kind: ApiKind| Ok((kind, self.base_url(kind, kind.first_id(), &openalex)?));
        ApiKind::ALL.into_iter().map(of).collect()
    }

    fn base_url(
        &self,
        kind: ApiKind,
        id: &str,
        openalex: &str,
    ) -> Result<Option<String>, CoreError> {
        let known = match kind {
            ApiKind::Openalex => Some(openalex),
            ApiKind::SemanticScholar => Some(crate::semantic_scholar::BASE_URL),
            ApiKind::Deepl => {
                let key = self.core.credential_store().get(id)?;
                crate::ocr::base_url(kind, key.as_ref())
            }
            _ => crate::ocr::base_url(kind, None),
        };
        Ok(known.map(str::to_owned))
    }

    fn has_keys(&self, kind: ApiKind, id: &str) -> Result<bool, CoreError> {
        for account in accounts(kind, id) {
            if self.core.credential_store().get(&account)?.is_none() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn read<T: serde::de::DeserializeOwned>(
        &self,
        key: &str,
    ) -> Result<Option<T>, CoreError> {
        let rows = read_rows(self.core.library()?.store.pool()).await?;
        let kept = rows.get(key).map(|kept| serde_json::from_str(kept));
        Ok(kept.transpose()?)
    }

    async fn write(&self, key: &str, value: &impl Serialize) -> Result<(), CoreError> {
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES (?, ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(key)
        .bind(serde_json::to_string(value)?)
        .execute(self.core.library()?.store.pool())
        .await?;
        Ok(())
    }

    async fn before(&self) -> Result<Before, CoreError> {
        Ok(self.read(BEFORE).await?.unwrap_or_default())
    }

    /// Until the first change these are the ones that an earlier version has keys of.
    pub(crate) async fn kept(&self) -> Result<Vec<Kept>, CoreError> {
        if let Some(kept) = self.read(APIS).await? {
            return Ok(kept);
        }
        let before = self.before().await?;
        let mut all = Vec::new();
        for kind in ApiKind::ALL {
            let id = kind.first_id();
            let is_server = kind == ApiKind::OpenaiCompatible;
            let was_used = match is_server {
                true => !before.endpoint.is_empty(),
                false => self.has_keys(kind, id)?,
            };
            if was_used {
                let model = before.models.get(Before::name_of(kind)).cloned();
                all.push(Kept {
                    id: id.to_owned(),
                    kind,
                    name: kind.name().to_owned(),
                    base_url: is_server.then(|| before.endpoint.clone()),
                    model: model.or_else(|| kind.default_model().map(str::to_owned)),
                    able: None,
                });
            }
        }
        Ok(all)
    }

    /// Adds an API or changes one, after asking it what its model can do. Fails with `InvalidInput`
    /// when something is missing that its kind needs, with `KeyRejected` for a wrong key. One that
    /// cannot be reached is added all the same.
    pub async fn put(&self, api: ApiDraft, keys: ApiKeys) -> Result<Api, CoreError> {
        let kind = api.kind;
        let missing = |what: &str| CoreError::InvalidInput(format!("{} needs {what}", kind.name()));
        let mut all = self.kept().await?;
        let only = (!kind.has_models()).then(|| kind.first_id().to_owned());
        let id = api.id.clone().or(only).unwrap_or_else(new_id);
        let at = all.iter().position(|one| one.id == id);
        if (api.id.is_some() && at.is_none()) || at.is_some_and(|at| all[at].kind != kind) {
            return Err(CoreError::InvalidInput(format!("there is no API {id}")));
        }
        let base_url = match kind {
            ApiKind::OpenaiCompatible => {
                let given = trimmed(&api.base_url).ok_or_else(|| missing("a base URL"))?;
                Some(address(&given)?)
            }
            _ => None,
        };
        let model = match kind.has_models() {
            true => Some(trimmed(&api.model).ok_or_else(|| missing("a model"))?),
            false => None,
        };
        let given = match kind {
            ApiKind::Papago => vec![keys.secret, keys.id],
            _ => vec![keys.key],
        };
        let accounts: Vec<String> = accounts(kind, &id);
        // A server on the user's own machine often takes no key.
        let is_free = kind == ApiKind::OpenaiCompatible;
        let store = self.core.credential_store();
        for (account, given) in accounts.iter().zip(&given) {
            match given {
                Some(given) if !(is_free && given.trim().is_empty()) => {
                    pasted_key(given, kind.name())?;
                }
                None if !is_free && store.get(account)?.is_none() => return Err(missing("a key")),
                _ => {}
            }
        }
        let mut kept = Kept {
            name: trimmed(&Some(api.name)).unwrap_or_else(|| kind.name().to_owned()),
            id: id.clone(),
            kind,
            base_url,
            model,
            able: None,
        };
        let before = at.map(|at| &all[at]);
        let is_same = |one: &&Kept| one.model == kept.model && one.base_url == kept.base_url;
        kept.able = before.filter(is_same).and_then(|one| one.able);
        if kind.has_models() && (kept.able.is_none() || given[0].is_some()) {
            let key = match &given[0] {
                Some(given) => Some(Secret::new(given.trim().to_owned())),
                None => store.get(&id)?,
            };
            let key = key.unwrap_or_else(|| Secret::new(String::new()));
            kept.able = crate::ocr::able(&kept, key).await?;
        }
        if kind == ApiKind::Openalex {
            let patch = SettingsPatch {
                openalex_base_url: Some(api.base_url.unwrap_or_default()),
                ..Default::default()
            };
            self.core.settings().update(patch).await?;
        }
        for (account, given) in accounts.iter().zip(given) {
            match given.as_deref().map(str::trim) {
                None => {}
                Some("") => store.delete(account)?,
                Some(key) if kind == ApiKind::Openalex => self.core.openalex().set_key(key)?,
                Some(key) => store.set(account, key)?,
            }
        }
        match at {
            Some(at) => all[at] = kept,
            None => all.push(kept),
        }
        self.write(APIS, &all).await?;
        self.core.background_queue().wake();
        let mut all = self.all().await?.into_iter();
        all.find(|one| one.id == id)
            .ok_or_else(|| CoreError::InvalidInput(format!("there is no API {id}")))
    }

    /// Forgets an API and its keys. What it was used for, a model on this machine does again.
    pub async fn remove(&self, id: &str) -> Result<(), CoreError> {
        let mut all = self.kept().await?;
        let Some(at) = all.iter().position(|one| one.id == id) else {
            return Ok(());
        };
        let mut tasks = self.tasks().await?;
        tasks.retain(|_, used| used != id);
        let removed = all.remove(at);
        self.write(TASKS, &tasks).await?;
        self.write(APIS, &all).await?;
        for account in accounts(removed.kind, id) {
            self.core.credential_store().delete(&account)?;
        }
        self.forget_usage(id).await?;
        if removed.kind == ApiKind::Openalex {
            let patch = SettingsPatch {
                openalex_base_url: Some(DEFAULT_OPENALEX_BASE_URL.to_owned()),
                ..Default::default()
            };
            self.core.settings().update(patch).await?;
        }
        self.core.background_queue().wake();
        Ok(())
    }

    /// The names of the models that a service tells, before it is added. Without a key the one that
    /// is stored for `id` is used, if it is for this address.
    pub async fn models(
        &self,
        kind: ApiKind,
        base_url: Option<&str>,
        key: Option<&str>,
        id: Option<&str>,
    ) -> Result<Vec<String>, CoreError> {
        if !kind.has_models() {
            return Ok(Vec::new());
        }
        let base_url = match kind {
            ApiKind::OpenaiCompatible => Some(address(base_url.unwrap_or_default())?),
            _ => None,
        };
        let mut key = trimmed(&key.map(str::to_owned));
        if let (None, Some(id)) = (&key, id) {
            let kept = self.kept().await?;
            let is_same =
                |one: &&Kept| one.id == id && one.kind == kind && one.base_url == base_url;
            if kept.iter().find(is_same).is_some() {
                let stored = self.core.credential_store().get(id)?;
                key = stored.map(|key| key.expose().to_owned());
            }
        }
        if key.is_none() && kind != ApiKind::OpenaiCompatible {
            return Err(CoreError::NoServiceKey(kind.name()));
        }
        let key = Secret::new(key.unwrap_or_default());
        crate::ocr::models_of(kind, base_url.as_deref(), &key).await
    }

    async fn tasks(&self) -> Result<BTreeMap<Task, String>, CoreError> {
        if let Some(kept) = self.read(TASKS).await? {
            return Ok(kept);
        }
        let before = self.before().await?.service;
        let mut kinds = ApiKind::ALL.into_iter();
        let used = kinds.find(|kind| before.as_deref() == Some(Before::name_of(*kind)));
        let used = used.map(|kind| (Task::Translation, kind.first_id().to_owned()));
        Ok(used.into_iter().collect())
    }

    /// The id of the API that does a task, `None` when a model on this machine does.
    pub async fn choice(&self, task: Task) -> Result<Option<String>, CoreError> {
        Ok(self.used(task).await?.map(|one| one.id))
    }

    pub(crate) async fn used(&self, task: Task) -> Result<Option<Kept>, CoreError> {
        // The keychain is not asked when a model on this machine does it.
        let Some(id) = self.tasks().await?.remove(&task) else {
            return Ok(None);
        };
        let mut all = self.kept().await?.into_iter();
        // Another model may have been given to it since it was chosen.
        Ok(all.find(|one| one.id == id && one.tasks().contains(&task)))
    }

    /// Fails with `InvalidInput` for an API that cannot do the task.
    pub async fn choose(&self, task: Task, api_id: Option<&str>) -> Result<(), CoreError> {
        let mut tasks = self.tasks().await?;
        match api_id {
            None => drop(tasks.remove(&task)),
            Some(id) => {
                let kept = self.kept().await?;
                let can = |one: &Kept| one.id == id && one.tasks().contains(&task);
                if !kept.iter().any(can) {
                    let reason = format!("the API {id} cannot do this");
                    return Err(CoreError::InvalidInput(reason));
                }
                tasks.insert(task, id.to_owned());
            }
        }
        self.write(TASKS, &tasks).await?;
        if task == Task::Translation && api_id.is_some() {
            self.core.translations().end().await;
        }
        self.core.background_queue().wake();
        Ok(())
    }

    /// Fails with `NoServiceKey` when a key is not stored that the API needs.
    pub(crate) fn keys_of(&self, api: &Kept) -> Result<Keys, CoreError> {
        let mut keys = Vec::new();
        for account in accounts(api.kind, &api.id) {
            keys.push(match self.core.credential_store().get(&account)? {
                Some(key) => key,
                None if api.kind == ApiKind::OpenaiCompatible => Secret::new(String::new()),
                None => return Err(CoreError::NoServiceKey(api.kind.name())),
            });
        }
        let id = (keys.len() > 1).then(|| keys.pop()).flatten();
        let key = keys.pop().ok_or(CoreError::NoServiceKey(api.kind.name()))?;
        Ok(Keys { key, id })
    }

    /// What language models are told to translate by. Empty when it is that of the app.
    pub(crate) async fn own_instruction(&self) -> Result<String, CoreError> {
        match self.read(INSTRUCTION).await? {
            Some(own) => Ok(own),
            None => Ok(self.before().await?.instruction),
        }
    }

    pub(crate) async fn keep_instruction(&self, own: &str) -> Result<(), CoreError> {
        self.write(INSTRUCTION, &own).await
    }
}
