//! 安装器 6 国语言国际化（简体中文、English、Français、Español、Русский、日本語）。

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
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

    pub fn short_name(&self) -> &'static str {
        match self {
            UiLang::Zh => "中文",
            UiLang::En => "EN",
            UiLang::Fr => "FR",
            UiLang::Es => "ES",
            UiLang::Ru => "RU",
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
            #[link(name = "kernel32")]
            extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            let primary = unsafe { GetUserDefaultUILanguage() } & 0x03FF;
            return match primary {
                0x04 => UiLang::Zh,
                0x09 => UiLang::En,
                0x0C => UiLang::Fr,
                0x0A => UiLang::Es,
                0x19 => UiLang::Ru,
                0x11 => UiLang::Ja,
                _ => UiLang::En,
            };
        }
        #[cfg(not(windows))]
        UiLang::En
    }
}

pub fn tr<'a>(lang: UiLang, zh: &'a str) -> &'a str {
    if lang == UiLang::Zh {
        return zh;
    }
    match (zh, lang) {
        ("欢迎与协议", UiLang::En) => "Welcome & License",
        ("欢迎与协议", UiLang::Fr) => "Bienvenue & Licence",
        ("欢迎与协议", UiLang::Es) => "Bienvenida y Licencia",
        ("欢迎与协议", UiLang::Ru) => "Лицензия",
        ("欢迎与协议", UiLang::Ja) => "ようこそ・ライセンス",

        ("安装选项", UiLang::En) => "Options",
        ("安装选项", UiLang::Fr) => "Options",
        ("安装选项", UiLang::Es) => "Opciones",
        ("安装选项", UiLang::Ru) => "Параметры",
        ("安装选项", UiLang::Ja) => "インストール設定",

        ("正在安装", UiLang::En) => "Installing",
        ("正在安装", UiLang::Fr) => "Installation",
        ("正在安装", UiLang::Es) => "Instalando",
        ("正在安装", UiLang::Ru) => "Установка",
        ("正在安装", UiLang::Ja) => "インストール中",

        ("完成", UiLang::En) => "Finish",
        ("完成", UiLang::Fr) => "Terminer",
        ("完成", UiLang::Es) => "Finalizar",
        ("完成", UiLang::Ru) => "Готово",
        ("完成", UiLang::Ja) => "完了",

        ("GitHub-d 安装向导", UiLang::En) => "GitHub-d Setup",
        ("GitHub-d 安装向导", UiLang::Fr) => "Installation de GitHub-d",
        ("GitHub-d 安装向导", UiLang::Es) => "Instalador de GitHub-d",
        ("GitHub-d 安装向导", UiLang::Ru) => "Установка GitHub-d",
        ("GitHub-d 安装向导", UiLang::Ja) => "GitHub-d セットアップ",

        ("GitHub-d 卸载程序", UiLang::En) => "Uninstall GitHub-d",
        ("GitHub-d 卸载程序", UiLang::Fr) => "Désinstaller GitHub-d",
        ("GitHub-d 卸载程序", UiLang::Es) => "Desinstalar GitHub-d",
        ("GitHub-d 卸载程序", UiLang::Ru) => "Удаление GitHub-d",
        ("GitHub-d 卸载程序", UiLang::Ja) => "GitHub-d アンインストール",

        ("轻量级跨平台 GitHub 原生桌面客户端（Rust + egui + Primer 设计语言）", UiLang::En) => {
            "Fast, lightweight native GitHub desktop client built with Rust, egui & Primer."
        }
        ("轻量级跨平台 GitHub 原生桌面客户端（Rust + egui + Primer 设计语言）", UiLang::Fr) => {
            "Client de bureau GitHub natif, rapide et léger (Rust + egui + Primer)."
        }
        ("轻量级跨平台 GitHub 原生桌面客户端（Rust + egui + Primer 设计语言）", UiLang::Es) => {
            "Cliente de escritorio GitHub nativo, rápido y ligero (Rust + egui + Primer)."
        }
        ("轻量级跨平台 GitHub 原生桌面客户端（Rust + egui + Primer 设计语言）", UiLang::Ru) => {
            "Лёгкий нативный клиент GitHub на Rust, egui и системе дизайна Primer."
        }
        ("轻量级跨平台 GitHub 原生桌面客户端（Rust + egui + Primer 设计语言）", UiLang::Ja) => {
            "Rust・egui・GitHub Primer デザインで構築された高速・軽量なネイティブ GitHub クライアント。"
        }

        ("我已阅读并同意 MIT 开源协议", UiLang::En) => "I accept the MIT License terms",
        ("我已阅读并同意 MIT 开源协议", UiLang::Fr) => "J'accepte les termes de la licence MIT",
        ("我已阅读并同意 MIT 开源协议", UiLang::Es) => "Acepto los términos de la licencia MIT",
        ("我已阅读并同意 MIT 开源协议", UiLang::Ru) => "Я принимаю условия лицензии MIT",
        ("我已阅读并同意 MIT 开源协议", UiLang::Ja) => "MIT ライセンス条項に同意します",

        ("下一步", UiLang::En) => "Next",
        ("下一步", UiLang::Fr) => "Suivant",
        ("下一步", UiLang::Es) => "Siguiente",
        ("下一步", UiLang::Ru) => "Далее",
        ("下一步", UiLang::Ja) => "次へ",

        ("上一步", UiLang::En) => "Back",
        ("上一步", UiLang::Fr) => "Précédent",
        ("上一步", UiLang::Es) => "Atrás",
        ("上一步", UiLang::Ru) => "Назад",
        ("上一步", UiLang::Ja) => "戻る",

        ("开始安装", UiLang::En) => "Install",
        ("开始安装", UiLang::Fr) => "Installer",
        ("开始安装", UiLang::Es) => "Instalar",
        ("开始安装", UiLang::Ru) => "Установить",
        ("开始安装", UiLang::Ja) => "インストール開始",

        ("安装目录", UiLang::En) => "Install location",
        ("安装目录", UiLang::Fr) => "Dossier d'installation",
        ("安装目录", UiLang::Es) => "Carpeta de instalación",
        ("安装目录", UiLang::Ru) => "Папка установки",
        ("安装目录", UiLang::Ja) => "インストール先フォルダ",

        ("浏览…", UiLang::En) => "Browse…",
        ("浏览…", UiLang::Fr) => "Parcourir…",
        ("浏览…", UiLang::Es) => "Examinar…",
        ("浏览…", UiLang::Ru) => "Обзор…",
        ("浏览…", UiLang::Ja) => "参照…",

        ("创建桌面快捷方式", UiLang::En) => "Create desktop shortcut",
        ("创建桌面快捷方式", UiLang::Fr) => "Créer un raccourci sur le bureau",
        ("创建桌面快捷方式", UiLang::Es) => "Crear acceso directo en el escritorio",
        ("创建桌面快捷方式", UiLang::Ru) => "Создать ярлык на рабочем столе",
        ("创建桌面快捷方式", UiLang::Ja) => "デスクトップにショートカットを作成",

        ("添加到开始菜单 / 应用启动器", UiLang::En) => "Add to Start Menu / App Launcher",
        ("添加到开始菜单 / 应用启动器", UiLang::Fr) => "Ajouter au menu Démarrer / Lanceur",
        ("添加到开始菜单 / 应用启动器", UiLang::Es) => "Añadir al menú Inicio / Lanzador",
        ("添加到开始菜单 / 应用启动器", UiLang::Ru) => "Добавить в меню Пуск / запуска",
        ("添加到开始菜单 / 应用启动器", UiLang::Ja) => "スタートメニュー / ランチャーに追加",

        ("注册系统「应用和功能」卸载入口（推荐）", UiLang::En) => {
            "Register in system Apps & Features uninstaller (recommended)"
        }
        ("注册系统「应用和功能」卸载入口（推荐）", UiLang::Fr) => {
            "Enregistrer dans les applications système (recommandé)"
        }
        ("注册系统「应用和功能」卸载入口（推荐）", UiLang::Es) => {
            "Registrar en Aplicaciones instaladas del sistema (recomendado)"
        }
        ("注册系统「应用和功能」卸载入口（推荐）", UiLang::Ru) => {
            "Зарегистрировать в списке программ системы (рекомендуется)"
        }
        ("注册系统「应用和功能」卸载入口（推荐）", UiLang::Ja) => {
            "システムの「アプリと機能」にアンインストーラーを登録（推奨）"
        }

        ("检测到目标目录已存在旧版本，安装时将自动覆盖升级。", UiLang::En) => {
            "Existing installation detected; it will be upgraded in place."
        }
        ("检测到目标目录已存在旧版本，安装时将自动覆盖升级。", UiLang::Fr) => {
            "Une installation existante a été détectée et sera mise à niveau."
        }
        ("检测到目标目录已存在旧版本，安装时将自动覆盖升级。", UiLang::Es) => {
            "Se detectó una versión anterior; se actualizará automáticamente."
        }
        ("检测到目标目录已存在旧版本，安装时将自动覆盖升级。", UiLang::Ru) => {
            "Найдена предыдущая версия; она будет автоматически обновлена."
        }
        ("检测到目标目录已存在旧版本，安装时将自动覆盖升级。", UiLang::Ja) => {
            "既存のインストールが検出されました。自動的に上書きアップグレードされます。"
        }

        ("正在安装 GitHub-d，请稍候…", UiLang::En) => "Installing GitHub-d, please wait…",
        ("正在安装 GitHub-d，请稍候…", UiLang::Fr) => "Installation de GitHub-d en cours…",
        ("正在安装 GitHub-d，请稍候…", UiLang::Es) => "Instalando GitHub-d, por favor espere…",
        ("正在安装 GitHub-d，请稍候…", UiLang::Ru) => "Установка GitHub-d, подождите…",
        ("正在安装 GitHub-d，请稍候…", UiLang::Ja) => "GitHub-d をインストールしています…",

        ("GitHub-d 安装完成！", UiLang::En) => "GitHub-d has been installed!",
        ("GitHub-d 安装完成！", UiLang::Fr) => "GitHub-d est installé !",
        ("GitHub-d 安装完成！", UiLang::Es) => "¡GitHub-d se ha instalado correctamente!",
        ("GitHub-d 安装完成！", UiLang::Ru) => "GitHub-d успешно установлен!",
        ("GitHub-d 安装完成！", UiLang::Ja) => "GitHub-d のインストールが完了しました！",

        ("立即启动 GitHub-d", UiLang::En) => "Launch GitHub-d",
        ("立即启动 GitHub-d", UiLang::Fr) => "Lancer GitHub-d",
        ("立即启动 GitHub-d", UiLang::Es) => "Iniciar GitHub-d",
        ("立即启动 GitHub-d", UiLang::Ru) => "Запустить GitHub-d",
        ("立即启动 GitHub-d", UiLang::Ja) => "GitHub-d を今すぐ起動",

        ("打开目录", UiLang::En) => "Open folder",
        ("打开目录", UiLang::Fr) => "Ouvrir le dossier",
        ("打开目录", UiLang::Es) => "Abrir carpeta",
        ("打开目录", UiLang::Ru) => "Открыть папку",
        ("打开目录", UiLang::Ja) => "フォルダを開く",

        ("安装失败", UiLang::En) => "Installation failed",
        ("安装失败", UiLang::Fr) => "Échec de l'installation",
        ("安装失败", UiLang::Es) => "Error en la instalación",
        ("安装失败", UiLang::Ru) => "Ошибка установки",
        ("安装失败", UiLang::Ja) => "インストールに失敗しました",

        ("确认卸载 GitHub-d", UiLang::En) => "Confirm Uninstall GitHub-d",
        ("确认卸载 GitHub-d", UiLang::Fr) => "Confirmer la désinstallation",
        ("确认卸载 GitHub-d", UiLang::Es) => "Confirmar desinstalación",
        ("确认卸载 GitHub-d", UiLang::Ru) => "Подтвердить удаление",
        ("确认卸载 GitHub-d", UiLang::Ja) => "GitHub-d のアンインストールを確認",

        ("卸载完成，目录将在退出后自动清理。", UiLang::En) => {
            "Uninstalled! Remaining files will be cleaned up on exit."
        }
        ("卸载完成，目录将在退出后自动清理。", UiLang::Fr) => {
            "Désinstallation terminée ! Le dossier sera nettoyé à la fermeture."
        }
        ("卸载完成，目录将在退出后自动清理。", UiLang::Es) => {
            "¡Desinstalado! Los archivos restantes se limpiarán al salir."
        }
        ("卸载完成，目录将在退出后自动清理。", UiLang::Ru) => {
            "Удаление завершено! Временные файлы будут очищены при выходе."
        }
        ("卸载完成，目录将在退出后自动清理。", UiLang::Ja) => {
            "アンインストールが完了しました。残りのフォルダは終了後に削除されます。"
        }

        _ => zh,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_six_languages_work() {
        let keys = ["欢迎与协议", "安装选项", "正在安装", "完成", "开始安装", "立即启动 GitHub-d"];
        for lang in UiLang::ALL {
            for k in keys {
                let s = tr(lang, k);
                assert!(!s.is_empty());
                if lang != UiLang::Zh {
                    assert_ne!(s, k);
                }
            }
        }
    }
}
