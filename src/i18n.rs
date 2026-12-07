//! 6 语言界面国际化（联合国 5 种 LTR 官方语言 + 日语）：
//! 简体中文 (zh-CN)、English (en)、Français (fr)、Español (es)、Русский (ru)、日本語 (ja)。

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiLang {
    #[default]
    Zh,
    En,
    Fr,
    Es,
    Ru,
    Ja,
}

impl UiLang {
    pub const ALL: [UiLang; 6] = [
        UiLang::Zh,
        UiLang::En,
        UiLang::Fr,
        UiLang::Es,
        UiLang::Ru,
        UiLang::Ja,
    ];

    pub fn code(&self) -> &'static str {
        match self {
            UiLang::Zh => "zh-CN",
            UiLang::En => "en",
            UiLang::Fr => "fr",
            UiLang::Es => "es",
            UiLang::Ru => "ru",
            UiLang::Ja => "ja",
        }
    }

    pub fn native_name(&self) -> &'static str {
        match self {
            UiLang::Zh => "简体中文",
            UiLang::En => "English",
            UiLang::Fr => "Français",
            UiLang::Es => "Español",
            UiLang::Ru => "Русский",
            UiLang::Ja => "日本語",
        }
    }

    pub fn from_code(s: &str) -> Option<Self> {
        let low = s.trim().to_ascii_lowercase();
        if low.starts_with("zh") {
            Some(UiLang::Zh)
        } else if low.starts_with("en") {
            Some(UiLang::En)
        } else if low.starts_with("fr") {
            Some(UiLang::Fr)
        } else if low.starts_with("es") {
            Some(UiLang::Es)
        } else if low.starts_with("ru") {
            Some(UiLang::Ru)
        } else if low.starts_with("ja") || low.starts_with("jp") {
            Some(UiLang::Ja)
        } else {
            None
        }
    }

    /// 首次启动时按系统环境变量或 Windows 区域设置自动选择界面语言
    pub fn detect_system() -> Self {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(var) {
                if let Some(l) = Self::from_code(&val) {
                    return l;
                }
            }
        }
        #[cfg(windows)]
        {
            if let Some(l) = detect_windows_lang() {
                return l;
            }
        }
        UiLang::En
    }
}

#[cfg(windows)]
fn detect_windows_lang() -> Option<UiLang> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    let primary = lang_id & 0x03FF;
    match primary {
        0x04 => Some(UiLang::Zh),
        0x09 => Some(UiLang::En),
        0x0C => Some(UiLang::Fr),
        0x0A => Some(UiLang::Es),
        0x19 => Some(UiLang::Ru),
        0x11 => Some(UiLang::Ja),
        _ => None,
    }
}

/// 零开销 UI 文本查表：简体中文原文作为 key，命中直接返回 &'static str，未命中回退原文。
pub fn tr<'a>(lang: UiLang, zh: &'a str) -> &'a str {
    if lang == UiLang::Zh {
        return zh;
    }
    match (zh, lang) {
        // ===== 面板标题 & 菜单 =====
        ("仓库", UiLang::En) => "Repositories",
        ("仓库", UiLang::Fr) => "Dépôts",
        ("仓库", UiLang::Es) => "Repositorios",
        ("仓库", UiLang::Ru) => "Репозитории",
        ("仓库", UiLang::Ja) => "リポジトリ",

        ("列表", UiLang::En) => "List",
        ("列表", UiLang::Fr) => "Liste",
        ("列表", UiLang::Es) => "Lista",
        ("列表", UiLang::Ru) => "Список",
        ("列表", UiLang::Ja) => "リスト",

        ("详情", UiLang::En) => "Detail",
        ("详情", UiLang::Fr) => "Détails",
        ("详情", UiLang::Es) => "Detalles",
        ("详情", UiLang::Ru) => "Детали",
        ("详情", UiLang::Ja) => "詳細",

        ("个人中心", UiLang::En) => "Profile",
        ("个人中心", UiLang::Fr) => "Profil",
        ("个人中心", UiLang::Es) => "Perfil",
        ("个人中心", UiLang::Ru) => "Профиль",
        ("个人中心", UiLang::Ja) => "プロフィール",

        ("通知", UiLang::En) => "Notifications",
        ("通知", UiLang::Fr) => "Notifications",
        ("通知", UiLang::Es) => "Notificaciones",
        ("通知", UiLang::Ru) => "Уведомления",
        ("通知", UiLang::Ja) => "通知",

        ("全局搜索", UiLang::En) => "Global Search",
        ("全局搜索", UiLang::Fr) => "Recherche globale",
        ("全局搜索", UiLang::Es) => "Búsqueda global",
        ("全局搜索", UiLang::Ru) => "Глобальный поиск",
        ("全局搜索", UiLang::Ja) => "グローバル検索",

        // ===== 工作区 =====
        ("默认三栏", UiLang::En) => "Default 3-Pane",
        ("默认三栏", UiLang::Fr) => "3 panneaux",
        ("默认三栏", UiLang::Es) => "3 paneles",
        ("默认三栏", UiLang::Ru) => "Стандарт (3)",
        ("默认三栏", UiLang::Ja) => "標準3ペイン",

        ("专注阅读", UiLang::En) => "Focus Read",
        ("专注阅读", UiLang::Fr) => "Lecture",
        ("专注阅读", UiLang::Es) => "Lectura",
        ("专注阅读", UiLang::Ru) => "Чтение",
        ("专注阅读", UiLang::Ja) => "集中閲覧",

        ("PR 审查", UiLang::En) => "PR Review",
        ("PR 审查", UiLang::Fr) => "Revue PR",
        ("PR 审查", UiLang::Es) => "Revisión PR",
        ("PR 审查", UiLang::Ru) => "Обзор PR",
        ("PR 审查", UiLang::Ja) => "PR レビュー",

        ("精简两栏", UiLang::En) => "Compact 2-Pane",
        ("精简两栏", UiLang::Fr) => "2 panneaux",
        ("精简两栏", UiLang::Es) => "2 paneles",
        ("精简两栏", UiLang::Ru) => "Компакт (2)",
        ("精简两栏", UiLang::Ja) => "2ペイン",

        ("工作区：", UiLang::En) => "Workspace:",
        ("工作区：", UiLang::Fr) => "Espace :",
        ("工作区：", UiLang::Es) => "Espacio:",
        ("工作区：", UiLang::Ru) => "Пространство:",
        ("工作区：", UiLang::Ja) => "ワークスペース:",

        // ===== 通用操作与状态 =====
        ("刷新", UiLang::En) => "Refresh",
        ("刷新", UiLang::Fr) => "Actualiser",
        ("刷新", UiLang::Es) => "Actualizar",
        ("刷新", UiLang::Ru) => "Обновить",
        ("刷新", UiLang::Ja) => "更新",

        ("刷新中…", UiLang::En) => "Refreshing…",
        ("刷新中…", UiLang::Fr) => "Actualisation…",
        ("刷新中…", UiLang::Es) => "Actualizando…",
        ("刷新中…", UiLang::Ru) => "Обновление…",
        ("刷新中…", UiLang::Ja) => "更新中…",

        ("关闭", UiLang::En) => "Close",
        ("关闭", UiLang::Fr) => "Fermer",
        ("关闭", UiLang::Es) => "Cerrar",
        ("关闭", UiLang::Ru) => "Закрыть",
        ("关闭", UiLang::Ja) => "閉じる",

        ("取消", UiLang::En) => "Cancel",
        ("取消", UiLang::Fr) => "Annuler",
        ("取消", UiLang::Es) => "Cancelar",
        ("取消", UiLang::Ru) => "Отмена",
        ("取消", UiLang::Ja) => "キャンセル",

        ("保存", UiLang::En) => "Save",
        ("保存", UiLang::Fr) => "Enregistrer",
        ("保存", UiLang::Es) => "Guardar",
        ("保存", UiLang::Ru) => "Сохранить",
        ("保存", UiLang::Ja) => "保存",

        ("新建", UiLang::En) => "New",
        ("新建", UiLang::Fr) => "Nouveau",
        ("新建", UiLang::Es) => "Nuevo",
        ("新建", UiLang::Ru) => "Создать",
        ("新建", UiLang::Ja) => "新規",

        ("删除", UiLang::En) => "Delete",
        ("删除", UiLang::Fr) => "Supprimer",
        ("删除", UiLang::Es) => "Eliminar",
        ("删除", UiLang::Ru) => "Удалить",
        ("删除", UiLang::Ja) => "削除",

        ("设置", UiLang::En) => "Settings",
        ("设置", UiLang::Fr) => "Paramètres",
        ("设置", UiLang::Es) => "Ajustes",
        ("设置", UiLang::Ru) => "Настройки",
        ("设置", UiLang::Ja) => "設定",

        ("搜索", UiLang::En) => "Search",
        ("搜索", UiLang::Fr) => "Rechercher",
        ("搜索", UiLang::Es) => "Buscar",
        ("搜索", UiLang::Ru) => "Поиск",
        ("搜索", UiLang::Ja) => "検索",

        ("加载更多", UiLang::En) => "Load more",
        ("加载更多", UiLang::Fr) => "Charger plus",
        ("加载更多", UiLang::Es) => "Cargar más",
        ("加载更多", UiLang::Ru) => "Загрузить ещё",
        ("加载更多", UiLang::Ja) => "さらに読み込む",

        ("重试", UiLang::En) => "Retry",
        ("重试", UiLang::Fr) => "Réessayer",
        ("重试", UiLang::Es) => "Reintentar",
        ("重试", UiLang::Ru) => "Повторить",
        ("重试", UiLang::Ja) => "再試行",

        ("网页打开 ↗", UiLang::En) => "Open in browser ↗",
        ("网页打开 ↗", UiLang::Fr) => "Ouvrir sur le web ↗",
        ("网页打开 ↗", UiLang::Es) => "Abrir en la web ↗",
        ("网页打开 ↗", UiLang::Ru) => "Открыть в браузере ↗",
        ("网页打开 ↗", UiLang::Ja) => "ブラウザで開く ↗",

        ("网页查看 ↗", UiLang::En) => "View on web ↗",
        ("网页查看 ↗", UiLang::Fr) => "Voir sur le web ↗",
        ("网页查看 ↗", UiLang::Es) => "Ver en la web ↗",
        ("网页查看 ↗", UiLang::Ru) => "Открыть на сайте ↗",
        ("网页查看 ↗", UiLang::Ja) => "Webで見る ↗",

        // ===== 顶栏与用户菜单 =====
        ("直达 owner/repo (Ctrl+K)…", UiLang::En) => "Jump to owner/repo (Ctrl+K)…",
        ("直达 owner/repo (Ctrl+K)…", UiLang::Fr) => "Aller à owner/repo (Ctrl+K)…",
        ("直达 owner/repo (Ctrl+K)…", UiLang::Es) => "Ir a owner/repo (Ctrl+K)…",
        ("直达 owner/repo (Ctrl+K)…", UiLang::Ru) => "Перейти к owner/repo (Ctrl+K)…",
        ("直达 owner/repo (Ctrl+K)…", UiLang::Ja) => "owner/repo へ移動 (Ctrl+K)…",

        ("全局搜索：词 / repo: / is:issue…", UiLang::En) => "Search: query / repo: / is:issue…",
        ("全局搜索：词 / repo: / is:issue…", UiLang::Fr) => "Recherche : mot / repo: / is:issue…",
        ("全局搜索：词 / repo: / is:issue…", UiLang::Es) => "Buscar: texto / repo: / is:issue…",
        ("全局搜索：词 / repo: / is:issue…", UiLang::Ru) => "Поиск: слово / repo: / is:issue…",
        ("全局搜索：词 / repo: / is:issue…", UiLang::Ja) => "検索: キーワード / repo: / is:issue…",

        ("个人资料", UiLang::En) => "Profile",
        ("个人资料", UiLang::Fr) => "Profil",
        ("个人资料", UiLang::Es) => "Perfil",
        ("个人资料", UiLang::Ru) => "Профиль",
        ("个人资料", UiLang::Ja) => "プロフィール",

        ("存储库", UiLang::En) => "Repositories",
        ("存储库", UiLang::Fr) => "Dépôts",
        ("存储库", UiLang::Es) => "Repositorios",
        ("存储库", UiLang::Ru) => "Репозитории",
        ("存储库", UiLang::Ja) => "リポジトリ",

        ("组织", UiLang::En) => "Organizations",
        ("组织", UiLang::Fr) => "Organisations",
        ("组织", UiLang::Es) => "Organizaciones",
        ("组织", UiLang::Ru) => "Организации",
        ("组织", UiLang::Ja) => "組織",

        ("全局翻译设置…", UiLang::En) => "Translation settings…",
        ("全局翻译设置…", UiLang::Fr) => "Paramètres de traduction…",
        ("全局翻译设置…", UiLang::Es) => "Ajustes de traducción…",
        ("全局翻译设置…", UiLang::Ru) => "Настройки перевода…",
        ("全局翻译设置…", UiLang::Ja) => "翻訳設定…",

        ("外观：切换为浅色", UiLang::En) => "Theme: Switch to Light",
        ("外观：切换为浅色", UiLang::Fr) => "Thème : Passer au clair",
        ("外观：切换为浅色", UiLang::Es) => "Tema: Cambiar a claro",
        ("外观：切换为浅色", UiLang::Ru) => "Тема: Светлая",
        ("外观：切换为浅色", UiLang::Ja) => "テーマ：ライトに切替",

        ("外观：切换为深色", UiLang::En) => "Theme: Switch to Dark",
        ("外观：切换为深色", UiLang::Fr) => "Thème : Passer au sombre",
        ("外观：切换为深色", UiLang::Es) => "Tema: Cambiar a oscuro",
        ("外观：切换为深色", UiLang::Ru) => "Тема: Тёмная",
        ("外观：切换为深色", UiLang::Ja) => "テーマ：ダークに切替",

        ("刷新全部数据", UiLang::En) => "Refresh all data",
        ("刷新全部数据", UiLang::Fr) => "Tout actualiser",
        ("刷新全部数据", UiLang::Es) => "Actualizar todo",
        ("刷新全部数据", UiLang::Ru) => "Обновить все данные",
        ("刷新全部数据", UiLang::Ja) => "すべて更新",

        // ===== 仓库侧栏 & 列表 =====
        ("筛选仓库…", UiLang::En) => "Filter repositories…",
        ("筛选仓库…", UiLang::Fr) => "Filtrer les dépôts…",
        ("筛选仓库…", UiLang::Es) => "Filtrar repositorios…",
        ("筛选仓库…", UiLang::Ru) => "Фильтр репозиториев…",
        ("筛选仓库…", UiLang::Ja) => "リポジトリを絞り込む…",

        ("筛选标题 / 作者 / #号", UiLang::En) => "Filter title / author / #number",
        ("筛选标题 / 作者 / #号", UiLang::Fr) => "Filtrer titre / auteur / #n°",
        ("筛选标题 / 作者 / #号", UiLang::Es) => "Filtrar título / autor / #n.°",
        ("筛选标题 / 作者 / #号", UiLang::Ru) => "Фильтр: заголовок / автор / #",
        ("筛选标题 / 作者 / #号", UiLang::Ja) => "タイトル / 作成者 / #番号で絞込",

        ("开放", UiLang::En) => "Open",
        ("开放", UiLang::Fr) => "Ouverts",
        ("开放", UiLang::Es) => "Abiertos",
        ("开放", UiLang::Ru) => "Открытые",
        ("开放", UiLang::Ja) => "オープン",

        ("已关闭", UiLang::En) => "Closed",
        ("已关闭", UiLang::Fr) => "Fermés",
        ("已关闭", UiLang::Es) => "Cerrados",
        ("已关闭", UiLang::Ru) => "Закрытые",
        ("已关闭", UiLang::Ja) => "クローズ",

        ("全部", UiLang::En) => "All",
        ("全部", UiLang::Fr) => "Tous",
        ("全部", UiLang::Es) => "Todos",
        ("全部", UiLang::Ru) => "Все",
        ("全部", UiLang::Ja) => "すべて",

        ("新建 Issue", UiLang::En) => "New Issue",
        ("新建 Issue", UiLang::Fr) => "Nouvelle Issue",
        ("新建 Issue", UiLang::Es) => "Nuevo Issue",
        ("新建 Issue", UiLang::Ru) => "Новая Issue",
        ("新建 Issue", UiLang::Ja) => "新規 Issue",

        ("公开", UiLang::En) => "Public",
        ("公开", UiLang::Fr) => "Public",
        ("公开", UiLang::Es) => "Público",
        ("公开", UiLang::Ru) => "Публичный",
        ("公开", UiLang::Ja) => "公開",

        ("私有", UiLang::En) => "Private",
        ("私有", UiLang::Fr) => "Privé",
        ("私有", UiLang::Es) => "Privado",
        ("私有", UiLang::Ru) => "Приватный",
        ("私有", UiLang::Ja) => "非公開",

        ("已归档", UiLang::En) => "Archived",
        ("已归档", UiLang::Fr) => "Archivé",
        ("已归档", UiLang::Es) => "Archivado",
        ("已归档", UiLang::Ru) => "В архиве",
        ("已归档", UiLang::Ja) => "アーカイブ",

        ("复制 Clone 地址", UiLang::En) => "Copy Clone URL",
        ("复制 Clone 地址", UiLang::Fr) => "Copier l'URL Clone",
        ("复制 Clone 地址", UiLang::Es) => "Copiar URL Clone",
        ("复制 Clone 地址", UiLang::Ru) => "Копировать Clone URL",
        ("复制 Clone 地址", UiLang::Ja) => "Clone URL をコピー",

        ("上级目录", UiLang::En) => "Parent dir",
        ("上级目录", UiLang::Fr) => "Dossier parent",
        ("上级目录", UiLang::Es) => "Carpeta superior",
        ("上级目录", UiLang::Ru) => "На уровень выше",
        ("上级目录", UiLang::Ja) => "上の階層へ",

        // ===== 详情面板 & 评论 & Release =====
        ("对话", UiLang::En) => "Conversation",
        ("对话", UiLang::Fr) => "Conversation",
        ("对话", UiLang::Es) => "Conversación",
        ("对话", UiLang::Ru) => "Обсуждение",
        ("对话", UiLang::Ja) => "会話",

        ("文件变更", UiLang::En) => "Files changed",
        ("文件变更", UiLang::Fr) => "Fichiers modifiés",
        ("文件变更", UiLang::Es) => "Archivos cambiados",
        ("文件变更", UiLang::Ru) => "Изменённые файлы",
        ("文件变更", UiLang::Ja) => "変更ファイル",

        ("编辑标签", UiLang::En) => "Edit labels",
        ("编辑标签", UiLang::Fr) => "Modifier les labels",
        ("编辑标签", UiLang::Es) => "Editar etiquetas",
        ("编辑标签", UiLang::Ru) => "Метки",
        ("编辑标签", UiLang::Ja) => "ラベルを編集",

        ("收起标签", UiLang::En) => "Hide labels",
        ("收起标签", UiLang::Fr) => "Masquer les labels",
        ("收起标签", UiLang::Es) => "Ocultar etiquetas",
        ("收起标签", UiLang::Ru) => "Скрыть метки",
        ("收起标签", UiLang::Ja) => "ラベルを閉じる",

        ("发表评论", UiLang::En) => "Comment",
        ("发表评论", UiLang::Fr) => "Commenter",
        ("发表评论", UiLang::Es) => "Comentar",
        ("发表评论", UiLang::Ru) => "Отправить",
        ("发表评论", UiLang::Ja) => "コメントする",

        ("发送中…", UiLang::En) => "Sending…",
        ("发送中…", UiLang::Fr) => "Envoi…",
        ("发送中…", UiLang::Es) => "Enviando…",
        ("发送中…", UiLang::Ru) => "Отправка…",
        ("发送中…", UiLang::Ja) => "送信中…",

        ("重新打开", UiLang::En) => "Reopen",
        ("重新打开", UiLang::Fr) => "Rouvrir",
        ("重新打开", UiLang::Es) => "Reabrir",
        ("重新打开", UiLang::Ru) => "Открыть снова",
        ("重新打开", UiLang::Ja) => "再開する",

        ("预发布", UiLang::En) => "Pre-release",
        ("预发布", UiLang::Fr) => "Pré-version",
        ("预发布", UiLang::Es) => "Preliminar",
        ("预发布", UiLang::Ru) => "Пре-релиз",
        ("预发布", UiLang::Ja) => "プレリリース",

        ("收起发布说明", UiLang::En) => "Collapse release notes",
        ("收起发布说明", UiLang::Fr) => "Réduire les notes",
        ("收起发布说明", UiLang::Es) => "Contraer notas",
        ("收起发布说明", UiLang::Ru) => "Свернуть описание",
        ("收起发布说明", UiLang::Ja) => "リリースノートを畳む",

        ("下载队列", UiLang::En) => "Download Queue",
        ("下载队列", UiLang::Fr) => "File de téléchargement",
        ("下载队列", UiLang::Es) => "Cola de descargas",
        ("下载队列", UiLang::Ru) => "Очередь загрузок",
        ("下载队列", UiLang::Ja) => "ダウンロードキュー",

        ("打开目录", UiLang::En) => "Open folder",
        ("打开目录", UiLang::Fr) => "Ouvrir le dossier",
        ("打开目录", UiLang::Es) => "Abrir carpeta",
        ("打开目录", UiLang::Ru) => "Открыть папку",
        ("打开目录", UiLang::Ja) => "フォルダを開く",

        // ===== 个人中心 & 组织主页 =====
        ("概述", UiLang::En) => "Overview",
        ("概述", UiLang::Fr) => "Aperçu",
        ("概述", UiLang::Es) => "Resumen",
        ("概述", UiLang::Ru) => "Обзор",
        ("概述", UiLang::Ja) => "概要",

        ("成员", UiLang::En) => "People",
        ("成员", UiLang::Fr) => "Membres",
        ("成员", UiLang::Es) => "Miembros",
        ("成员", UiLang::Ru) => "Участники",
        ("成员", UiLang::Ja) => "メンバー",

        ("← 返回个人中心", UiLang::En) => "← Back to Profile",
        ("← 返回个人中心", UiLang::Fr) => "← Retour au profil",
        ("← 返回个人中心", UiLang::Es) => "← Volver al perfil",
        ("← 返回个人中心", UiLang::Ru) => "← Назад в профиль",
        ("← 返回个人中心", UiLang::Ja) => "← プロフィールへ戻る",

        ("组织设置 ↗", UiLang::En) => "Org settings ↗",
        ("组织设置 ↗", UiLang::Fr) => "Paramètres org ↗",
        ("组织设置 ↗", UiLang::Es) => "Ajustes de org ↗",
        ("组织设置 ↗", UiLang::Ru) => "Настройки орг. ↗",
        ("组织设置 ↗", UiLang::Ja) => "組織設定 ↗",

        ("进入组织主页", UiLang::En) => "Open Org Home",
        ("进入组织主页", UiLang::Fr) => "Ouvrir l'organisation",
        ("进入组织主页", UiLang::Es) => "Abrir organización",
        ("进入组织主页", UiLang::Ru) => "Открыть профиль орг.",
        ("进入组织主页", UiLang::Ja) => "組織ページを開く",

        ("近期活跃仓库", UiLang::En) => "Recently active repositories",
        ("近期活跃仓库", UiLang::Fr) => "Dépôts récemment actifs",
        ("近期活跃仓库", UiLang::Es) => "Repositorios activos",
        ("近期活跃仓库", UiLang::Ru) => "Активные репозитории",
        ("近期活跃仓库", UiLang::Ja) => "最近更新されたリポジトリ",

        ("常用语言", UiLang::En) => "Top languages",
        ("常用语言", UiLang::Fr) => "Langages principaux",
        ("常用语言", UiLang::Es) => "Lenguajes principales",
        ("常用语言", UiLang::Ru) => "Основные языки",
        ("常用语言", UiLang::Ja) => "よく使う言語",

        ("公开成员", UiLang::En) => "Public members",
        ("公开成员", UiLang::Fr) => "Membres publics",
        ("公开成员", UiLang::Es) => "Miembros públicos",
        ("公开成员", UiLang::Ru) => "Публичные участники",
        ("公开成员", UiLang::Ja) => "公開メンバー",

        ("全部语言", UiLang::En) => "All languages",
        ("全部语言", UiLang::Fr) => "Tous les langages",
        ("全部语言", UiLang::Es) => "Todos los lenguajes",
        ("全部语言", UiLang::Ru) => "Все языки",
        ("全部语言", UiLang::Ja) => "すべての言語",

        ("最近更新", UiLang::En) => "Recently updated",
        ("最近更新", UiLang::Fr) => "Mis à jour",
        ("最近更新", UiLang::Es) => "Recientes",
        ("最近更新", UiLang::Ru) => "Недавние",
        ("最近更新", UiLang::Ja) => "更新順",

        ("星标最多", UiLang::En) => "Most stars",
        ("星标最多", UiLang::Fr) => "Plus d'étoiles",
        ("星标最多", UiLang::Es) => "Más estrellas",
        ("星标最多", UiLang::Ru) => "По звёздам",
        ("星标最多", UiLang::Ja) => "スター順",

        ("名称", UiLang::En) => "Name",
        ("名称", UiLang::Fr) => "Nom",
        ("名称", UiLang::Es) => "Nombre",
        ("名称", UiLang::Ru) => "Имя",
        ("名称", UiLang::Ja) => "名前順",

        ("筛选仓库名 / 描述 / 主题…", UiLang::En) => "Filter name / description / topic…",
        ("筛选仓库名 / 描述 / 主题…", UiLang::Fr) => "Filtrer nom / description / sujet…",
        ("筛选仓库名 / 描述 / 主题…", UiLang::Es) => "Filtrar nombre / descripción / tema…",
        ("筛选仓库名 / 描述 / 主题…", UiLang::Ru) => "Фильтр: имя / описание / тема…",
        ("筛选仓库名 / 描述 / 主题…", UiLang::Ja) => "名前 / 説明 / トピックで絞込…",

        ("已验证", UiLang::En) => "Verified",
        ("已验证", UiLang::Fr) => "Vérifié",
        ("已验证", UiLang::Es) => "Verificado",
        ("已验证", UiLang::Ru) => "Подтверждено",
        ("已验证", UiLang::Ja) => "認証済み",

        ("所有者", UiLang::En) => "Owner",
        ("所有者", UiLang::Fr) => "Propriétaire",
        ("所有者", UiLang::Es) => "Propietario",
        ("所有者", UiLang::Ru) => "Владелец",
        ("所有者", UiLang::Ja) => "オーナー",

        ("公开成员身份", UiLang::En) => "Public member",
        ("公开成员身份", UiLang::Fr) => "Membre public",
        ("公开成员身份", UiLang::Es) => "Miembro público",
        ("公开成员身份", UiLang::Ru) => "Публичный участник",
        ("公开成员身份", UiLang::Ja) => "公開メンバー",

        // ===== 通知 & 搜索 =====
        ("通知收件箱", UiLang::En) => "Inbox",
        ("通知收件箱", UiLang::Fr) => "Boîte de réception",
        ("通知收件箱", UiLang::Es) => "Bandeja",
        ("通知收件箱", UiLang::Ru) => "Входящие",
        ("通知收件箱", UiLang::Ja) => "受信トレイ",

        ("仅未读", UiLang::En) => "Unread",
        ("仅未读", UiLang::Fr) => "Non lus",
        ("仅未读", UiLang::Es) => "No leídos",
        ("仅未读", UiLang::Ru) => "Непрочитанные",
        ("仅未读", UiLang::Ja) => "未読のみ",

        ("标为已读", UiLang::En) => "Mark read",
        ("标为已读", UiLang::Fr) => "Marquer lu",
        ("标为已读", UiLang::Es) => "Marcar leído",
        ("标为已读", UiLang::Ru) => "Прочитано",
        ("标为已读", UiLang::Ja) => "既読にする",

        // ===== 设置弹窗 =====
        ("组织管理", UiLang::En) => "Organizations",
        ("组织管理", UiLang::Fr) => "Organisations",
        ("组织管理", UiLang::Es) => "Organizaciones",
        ("组织管理", UiLang::Ru) => "Организации",
        ("组织管理", UiLang::Ja) => "組織管理",

        ("外观与排版", UiLang::En) => "Appearance",
        ("外观与排版", UiLang::Fr) => "Apparence",
        ("外观与排版", UiLang::Es) => "Apariencia",
        ("外观与排版", UiLang::Ru) => "Внешний вид",
        ("外观与排版", UiLang::Ja) => "外観とレイアウト",

        ("全局翻译", UiLang::En) => "Translation",
        ("全局翻译", UiLang::Fr) => "Traduction",
        ("全局翻译", UiLang::Es) => "Traducción",
        ("全局翻译", UiLang::Ru) => "Перевод",
        ("全局翻译", UiLang::Ja) => "翻訳設定",

        ("下载设置", UiLang::En) => "Downloads",
        ("下载设置", UiLang::Fr) => "Téléchargements",
        ("下载设置", UiLang::Es) => "Descargas",
        ("下载设置", UiLang::Ru) => "Загрузки",
        ("下载设置", UiLang::Ja) => "ダウンロード設定",

        ("缓存与工作区", UiLang::En) => "Cache & Layout",
        ("缓存与工作区", UiLang::Fr) => "Cache & Espace",
        ("缓存与工作区", UiLang::Es) => "Caché y Diseño",
        ("缓存与工作区", UiLang::Ru) => "Кэш и макет",
        ("缓存与工作区", UiLang::Ja) => "キャッシュとレイアウト",

        ("界面语言", UiLang::En) => "Interface language",
        ("界面语言", UiLang::Fr) => "Langue de l'interface",
        ("界面语言", UiLang::Es) => "Idioma de la interfaz",
        ("界面语言", UiLang::Ru) => "Язык интерфейса",
        ("界面语言", UiLang::Ja) => "表示言語",

        ("主题配色", UiLang::En) => "Color theme",
        ("主题配色", UiLang::Fr) => "Thème de couleur",
        ("主题配色", UiLang::Es) => "Tema de color",
        ("主题配色", UiLang::Ru) => "Цветовая тема",
        ("主题配色", UiLang::Ja) => "カラーテーマ",

        ("界面缩放比例", UiLang::En) => "UI scale",
        ("界面缩放比例", UiLang::Fr) => "Échelle de l'interface",
        ("界面缩放比例", UiLang::Es) => "Escala de interfaz",
        ("界面缩放比例", UiLang::Ru) => "Масштаб интерфейса",
        ("界面缩放比例", UiLang::Ja) => "UI スケール",

        ("深色 (GitHub Dark)", UiLang::En) => "Dark (GitHub Dark)",
        ("深色 (GitHub Dark)", UiLang::Fr) => "Sombre (GitHub Dark)",
        ("深色 (GitHub Dark)", UiLang::Es) => "Oscuro (GitHub Dark)",
        ("深色 (GitHub Dark)", UiLang::Ru) => "Тёмная (GitHub Dark)",
        ("深色 (GitHub Dark)", UiLang::Ja) => "ダーク (GitHub Dark)",

        ("浅色 (GitHub Light)", UiLang::En) => "Light (GitHub Light)",
        ("浅色 (GitHub Light)", UiLang::Fr) => "Clair (GitHub Light)",
        ("浅色 (GitHub Light)", UiLang::Es) => "Claro (GitHub Light)",
        ("浅色 (GitHub Light)", UiLang::Ru) => "Светлая (GitHub Light)",
        ("浅色 (GitHub Light)", UiLang::Ja) => "ライト (GitHub Light)",

        ("公开个人资料", UiLang::En) => "Public profile",
        ("公开个人资料", UiLang::Fr) => "Profil public",
        ("公开个人资料", UiLang::Es) => "Perfil público",
        ("公开个人资料", UiLang::Ru) => "Публичный профиль",
        ("公开个人资料", UiLang::Ja) => "公開プロフィール",

        ("保存资料", UiLang::En) => "Save profile",
        ("保存资料", UiLang::Fr) => "Enregistrer le profil",
        ("保存资料", UiLang::Es) => "Guardar perfil",
        ("保存资料", UiLang::Ru) => "Сохранить профиль",
        ("保存资料", UiLang::Ja) => "プロフィールを保存",

        ("新建组织 ↗", UiLang::En) => "New organization ↗",
        ("新建组织 ↗", UiLang::Fr) => "Nouvelle organisation ↗",
        ("新建组织 ↗", UiLang::Es) => "Nueva organización ↗",
        ("新建组织 ↗", UiLang::Ru) => "Создать организацию ↗",
        ("新建组织 ↗", UiLang::Ja) => "新しい組織を作成 ↗",

        ("网页管理 ↗", UiLang::En) => "Manage on web ↗",
        ("网页管理 ↗", UiLang::Fr) => "Gérer sur le web ↗",
        ("网页管理 ↗", UiLang::Es) => "Gestionar en web ↗",
        ("网页管理 ↗", UiLang::Ru) => "Управление на сайте ↗",
        ("网页管理 ↗", UiLang::Ja) => "Webで管理 ↗",

        ("打开主页", UiLang::En) => "Open Home",
        ("打开主页", UiLang::Fr) => "Ouvrir",
        ("打开主页", UiLang::Es) => "Abrir",
        ("打开主页", UiLang::Ru) => "Открыть",
        ("打开主页", UiLang::Ja) => "ホームを開く",

        ("网页设置 ↗", UiLang::En) => "Web settings ↗",
        ("网页设置 ↗", UiLang::Fr) => "Paramètres web ↗",
        ("网页设置 ↗", UiLang::Es) => "Ajustes web ↗",
        ("网页设置 ↗", UiLang::Ru) => "Настройки на сайте ↗",
        ("网页设置 ↗", UiLang::Ja) => "Web設定 ↗",

        // ===== 下载弹窗 & 平台 =====
        ("下载发布文件", UiLang::En) => "Download Release Asset",
        ("下载发布文件", UiLang::Fr) => "Télécharger un fichier",
        ("下载发布文件", UiLang::Es) => "Descargar archivo",
        ("下载发布文件", UiLang::Ru) => "Скачать файл релиза",
        ("下载发布文件", UiLang::Ja) => "リリースファイルをダウンロード",

        ("下一步（开始下载）", UiLang::En) => "Next (Start Download)",
        ("下一步（开始下载）", UiLang::Fr) => "Suivant (Télécharger)",
        ("下一步（开始下载）", UiLang::Es) => "Siguiente (Descargar)",
        ("下一步（开始下载）", UiLang::Ru) => "Далее (Скачать)",
        ("下一步（开始下载）", UiLang::Ja) => "次へ（ダウンロード開始）",

        ("选择目录…", UiLang::En) => "Browse…",
        ("选择目录…", UiLang::Fr) => "Parcourir…",
        ("选择目录…", UiLang::Es) => "Examinar…",
        ("选择目录…", UiLang::Ru) => "Обзор…",
        ("选择目录…", UiLang::Ja) => "参照…",

        ("其他 / 源码与校验文件", UiLang::En) => "Other / Source & Checksums",
        ("其他 / 源码与校验文件", UiLang::Fr) => "Autres / Sources & Sommes",
        ("其他 / 源码与校验文件", UiLang::Es) => "Otros / Código y Checksums",
        ("其他 / 源码与校验文件", UiLang::Ru) => "Другое / Исходники и хэши",
        ("其他 / 源码与校验文件", UiLang::Ja) => "その他 / ソース・チェックサム",

        ("已重置内置工作区", UiLang::En) => "Built-in workspaces reset",
        ("已重置内置工作区", UiLang::Fr) => "Espaces réinitialisés",
        ("已重置内置工作区", UiLang::Es) => "Espacios restablecidos",
        ("已重置内置工作区", UiLang::Ru) => "Макеты сброшены",
        ("已重置内置工作区", UiLang::Ja) => "ワークスペースをリセットしました",

        _ => zh,
    }
}

pub fn fmt_rel_time(lang: UiLang, secs_ago: i64) -> String {
    if secs_ago < 60 {
        return match lang {
            UiLang::Zh => "刚刚".to_string(),
            UiLang::En => "just now".to_string(),
            UiLang::Fr => "à l'instant".to_string(),
            UiLang::Es => "ahora mismo".to_string(),
            UiLang::Ru => "только что".to_string(),
            UiLang::Ja => "たった今".to_string(),
        };
    }
    if secs_ago < 3600 {
        let m = secs_ago / 60;
        return match lang {
            UiLang::Zh => format!("{m} 分钟前"),
            UiLang::En => format!("{m}m ago"),
            UiLang::Fr => format!("il y a {m} min"),
            UiLang::Es => format!("hace {m} min"),
            UiLang::Ru => format!("{m} мин назад"),
            UiLang::Ja => format!("{m} 分前"),
        };
    }
    if secs_ago < 86400 {
        let h = secs_ago / 3600;
        return match lang {
            UiLang::Zh => format!("{h} 小时前"),
            UiLang::En => format!("{h}h ago"),
            UiLang::Fr => format!("il y a {h} h"),
            UiLang::Es => format!("hace {h} h"),
            UiLang::Ru => format!("{h} ч назад"),
            UiLang::Ja => format!("{h} 時間前"),
        };
    }
    let days = secs_ago / 86400;
    if days < 30 {
        return match lang {
            UiLang::Zh => format!("{days} 天前"),
            UiLang::En => format!("{days}d ago"),
            UiLang::Fr => format!("il y a {days} j"),
            UiLang::Es => format!("hace {days} d"),
            UiLang::Ru => format!("{days} дн. назад"),
            UiLang::Ja => format!("{days} 日前"),
        };
    }
    if days < 365 {
        let mo = days / 30;
        return match lang {
            UiLang::Zh => format!("{mo} 个月前"),
            UiLang::En => format!("{mo}mo ago"),
            UiLang::Fr => format!("il y a {mo} mois"),
            UiLang::Es => format!("hace {mo} m"),
            UiLang::Ru => format!("{mo} мес. назад"),
            UiLang::Ja => format!("{mo} か月前"),
        };
    }
    let yr = days / 365;
    match lang {
        UiLang::Zh => format!("{yr} 年前"),
        UiLang::En => format!("{yr}y ago"),
        UiLang::Fr => format!("il y a {yr} an(s)"),
        UiLang::Es => format!("hace {yr} a"),
        UiLang::Ru => format!("{yr} г. назад"),
        UiLang::Ja => format!("{yr} 年前"),
    }
}

pub fn fmt_public_repos(lang: UiLang, n: u32) -> String {
    match lang {
        UiLang::Zh => format!("{n} 个公开仓库"),
        UiLang::En => format!("{n} public repos"),
        UiLang::Fr => format!("{n} dépôts publics"),
        UiLang::Es => format!("{n} repos públicos"),
        UiLang::Ru => format!("{n} публ. репо"),
        UiLang::Ja => format!("公開リポジトリ {n}"),
    }
}

pub fn fmt_followers(lang: UiLang, n: u32) -> String {
    match lang {
        UiLang::Zh => format!("{n} 关注者"),
        UiLang::En => format!("{n} followers"),
        UiLang::Fr => format!("{n} abonnés"),
        UiLang::Es => format!("{n} seguidores"),
        UiLang::Ru => format!("{n} подписч."),
        UiLang::Ja => format!("フォロワー {n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_languages_translate_core_keys() {
        let keys = [
            "仓库",
            "列表",
            "详情",
            "个人中心",
            "通知",
            "全局搜索",
            "设置",
            "刷新",
            "组织管理",
            "下载发布文件",
        ];
        for lang in UiLang::ALL {
            assert!(!lang.code().is_empty());
            assert!(!lang.native_name().is_empty());
            assert_eq!(UiLang::from_code(lang.code()), Some(lang));
            assert!(!fmt_rel_time(lang, 30).is_empty());
            assert!(!fmt_rel_time(lang, 3600 * 5).is_empty());
            for k in keys {
                let s = tr(lang, k);
                assert!(!s.is_empty());
                if lang != UiLang::Zh && !(lang == UiLang::Ja && k == "通知") {
                    assert_ne!(s, k, "missing translation for {k} in {:?}", lang);
                }
            }
        }
    }
}
