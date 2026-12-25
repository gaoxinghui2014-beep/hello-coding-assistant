//! Palette audit tests to prevent color drift.
//!
//! These tests ensure that deprecated colors are not used directly in
//! user-visible code. Backward-compatible DeepSeek aliases should point
//! at the current Coding Assistant semantic tokens instead of stale brand RGBs.

use ratatui::style::Color;

fn color_to_rgb(color: Color) -> (u8, u8, u8) {
    match color {
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Black => (0, 0, 0),
        Color::White => (255, 255, 255),
        Color::Gray => (128, 128, 128),
        Color::DarkGray => (169, 169, 169),
        Color::Red => (255, 0, 0),
        Color::LightRed => (255, 102, 102),
        Color::Green => (0, 255, 0),
        Color::LightGreen => (102, 255, 102),
        Color::Yellow => (255, 255, 0),
        Color::LightYellow => (255, 255, 153),
        Color::Blue => (0, 0, 255),
        Color::LightBlue => (102, 153, 255),
        Color::Magenta => (255, 0, 255),
        Color::LightMagenta => (255, 153, 255),
        Color::Cyan => (0, 255, 255),
        Color::LightCyan => (153, 255, 255),
        _ => panic!("unsupported color variant for contrast test: {color:?}"),
    }
}

fn linearize_srgb(component: u8) -> f64 {
    let srgb = f64::from(component) / 255.0;
    if srgb <= 0.04045 {
        srgb / 12.92
    } else {
        ((srgb + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(color: Color) -> f64 {
    let (r, g, b) = color_to_rgb(color);
    0.2126 * linearize_srgb(r) + 0.7152 * linearize_srgb(g) + 0.0722 * linearize_srgb(b)
}

fn contrast_ratio(foreground: Color, background: Color) -> f64 {
    let fg = relative_luminance(foreground);
    let bg = relative_luminance(background);
    if fg >= bg {
        (fg + 0.05) / (bg + 0.05)
    } else {
        (bg + 0.05) / (fg + 0.05)
    }
}

fn assert_min_contrast(label: &str, foreground: Color, background: Color, min_ratio: f64) {
    let ratio = contrast_ratio(foreground, background);
    assert!(
        ratio >= min_ratio,
        "{label} contrast {ratio:.2} is below minimum {min_ratio:.2}"
    );
}

// NOTE: The deprecated color audit (DEEPSEEK_AQUA) was removed because
// the deprecated constant no longer exists in the palette.

#[test]
fn verify_status_success_uses_success_token() {
    assert_eq!(
        coding_assistant_palette::STATUS_SUCCESS,
        Color::Rgb(
            coding_assistant_palette::WHALE_SUCCESS_RGB.0,
            coding_assistant_palette::WHALE_SUCCESS_RGB.1,
            coding_assistant_palette::WHALE_SUCCESS_RGB.2
        ),
        "STATUS_SUCCESS should use the current success token"
    );
    assert_ne!(
        coding_assistant_palette::STATUS_SUCCESS,
        coding_assistant_palette::WHALE_ACTION,
        "STATUS_SUCCESS should not regress to the primary accent"
    );
}

#[test]
fn whale_roles_are_pinned_and_non_colliding() {
    assert_eq!(coding_assistant_palette::WHALE_BG_RGB, (7, 12, 29));
    assert_eq!(coding_assistant_palette::WHALE_PANEL_RGB, (16, 28, 64));
    assert_eq!(coding_assistant_palette::WHALE_ELEVATED_RGB, (26, 44, 99));
    assert_eq!(coding_assistant_palette::WHALE_ACTION_RGB, (148, 190, 255));
    assert_eq!(
        coding_assistant_palette::WHALE_ACCENT_SECONDARY_RGB,
        (79, 209, 197)
    );
    assert_eq!(coding_assistant_palette::WHALE_HUMAN_RGB, (240, 190, 130));
    assert_eq!(coding_assistant_palette::WHALE_WARNING_RGB, (255, 122, 89));
    assert_eq!(coding_assistant_palette::WHALE_ERROR_RGB, (244, 168, 160));
    assert_eq!(coding_assistant_palette::WHALE_MODE_AGENT_RGB, (126, 180, 232));
    assert_eq!(coding_assistant_palette::WHALE_MODE_YOLO_RGB, (255, 112, 160));
    assert_eq!(coding_assistant_palette::WHALE_MODE_PLAN_RGB, (185, 220, 236));
    assert_eq!(coding_assistant_palette::WHALE_MODE_OPERATE_RGB, (173, 136, 255));
    assert_eq!(coding_assistant_palette::LIGHT_SUCCESS_FG_RGB, (20, 118, 61));
    assert_eq!(coding_assistant_palette::LIGHT_MODE_AGENT_RGB, (22, 54, 178));
    assert_eq!(coding_assistant_palette::LIGHT_MODE_PLAN_RGB, (52, 92, 128));
    assert_eq!(coding_assistant_palette::LIGHT_OPERATE_RGB, (112, 71, 184));
    assert_eq!(coding_assistant_palette::LIGHT_MODE_YOLO_RGB, (181, 35, 90));
    assert_eq!(
        coding_assistant_palette::LIGHT_USER_BODY,
        coding_assistant_palette::LIGHT_SUCCESS_FG
    );

    let ui = coding_assistant_palette::UI_THEME;
    assert_eq!(ui.accent_primary, coding_assistant_palette::WHALE_ACTION);
    assert_eq!(ui.info, coding_assistant_palette::WHALE_ACTION);
    assert_eq!(ui.status_working, coding_assistant_palette::WHALE_LIVE);
    assert_eq!(ui.accent_action, coding_assistant_palette::WHALE_HUMAN);
    assert_eq!(ui.warning, coding_assistant_palette::STATUS_WARNING);
    assert_eq!(ui.error_fg, coding_assistant_palette::WHALE_ERROR);
    assert_eq!(ui.mode_operate, coding_assistant_palette::MODE_OPERATE);
    assert_ne!(
        ui.mode_plan, ui.accent_action,
        "Plan is structural; Signal Gold is reserved for human attention"
    );
    assert_ne!(
        ui.status_working, ui.success,
        "live and done need separate ink"
    );
    assert_ne!(ui.accent_action, ui.warning, "human asks are not warnings");
    assert_ne!(
        ui.warning, ui.error_fg,
        "warning and danger must not collapse"
    );

    let foreground_domains = [
        ("action", coding_assistant_palette::WHALE_ACTION),
        ("live", coding_assistant_palette::WHALE_LIVE),
        ("human", coding_assistant_palette::WHALE_HUMAN),
        ("success", coding_assistant_palette::STATUS_SUCCESS),
        ("warning", coding_assistant_palette::STATUS_WARNING),
        ("danger", coding_assistant_palette::WHALE_ERROR),
        ("agent mode", coding_assistant_palette::MODE_AGENT),
        ("full-access mode", coding_assistant_palette::MODE_YOLO),
        ("plan mode", coding_assistant_palette::MODE_PLAN),
        ("operate mode", coding_assistant_palette::MODE_OPERATE),
        ("reasoning", coding_assistant_palette::TEXT_REASONING),
        ("diff added", coding_assistant_palette::DIFF_ADDED),
    ];
    for (index, (left_name, left)) in foreground_domains.iter().enumerate() {
        for (right_name, right) in foreground_domains.iter().skip(index + 1) {
            assert_ne!(
                left, right,
                "raw foreground adaptation domains '{left_name}' and '{right_name}' collide"
            );
        }
    }

    let background_domains = [
        ("base", coding_assistant_palette::WHALE_BG),
        ("panel", coding_assistant_palette::WHALE_PANEL),
        ("composer", coding_assistant_palette::WHALE_COMPOSER),
        ("elevated", coding_assistant_palette::SURFACE_ELEVATED),
        ("tool", coding_assistant_palette::SURFACE_TOOL),
        ("tool active", coding_assistant_palette::SURFACE_TOOL_ACTIVE),
        ("reasoning", coding_assistant_palette::SURFACE_REASONING),
        ("reasoning tint", coding_assistant_palette::SURFACE_REASONING_TINT),
        (
            "reasoning active",
            coding_assistant_palette::SURFACE_REASONING_ACTIVE,
        ),
        ("success", coding_assistant_palette::SURFACE_SUCCESS),
        ("error", coding_assistant_palette::SURFACE_ERROR),
        ("selection", coding_assistant_palette::SELECTION_BG),
        ("diff added", coding_assistant_palette::DIFF_ADDED_BG),
        ("diff deleted", coding_assistant_palette::DIFF_DELETED_BG),
    ];
    for (index, (left_name, left)) in background_domains.iter().enumerate() {
        for (right_name, right) in background_domains.iter().skip(index + 1) {
            assert_ne!(
                left, right,
                "raw background adaptation domains '{left_name}' and '{right_name}' collide"
            );
        }
    }
}

#[test]
fn contrast_guardrails_for_key_ui_pairs() {
    let min_readable = 4.5;

    assert_min_contrast(
        "TEXT_BODY on WHALE_BG",
        coding_assistant_palette::TEXT_BODY,
        coding_assistant_palette::WHALE_BG,
        min_readable,
    );
    assert_min_contrast(
        "TEXT_SECONDARY on WHALE_BG",
        coding_assistant_palette::TEXT_SECONDARY,
        coding_assistant_palette::WHALE_BG,
        min_readable,
    );
    assert_min_contrast(
        "TEXT_HINT on WHALE_BG",
        coding_assistant_palette::TEXT_HINT,
        coding_assistant_palette::WHALE_BG,
        min_readable,
    );
    assert_min_contrast(
        "STATUS_WARNING on WHALE_BG",
        coding_assistant_palette::STATUS_WARNING,
        coding_assistant_palette::WHALE_BG,
        min_readable,
    );
    assert_min_contrast(
        "STATUS_ERROR on WHALE_BG",
        coding_assistant_palette::STATUS_ERROR,
        coding_assistant_palette::WHALE_BG,
        min_readable,
    );
    assert_min_contrast(
        "SELECTION_TEXT on SELECTION_BG",
        coding_assistant_palette::SELECTION_TEXT,
        coding_assistant_palette::SELECTION_BG,
        min_readable,
    );
    assert_min_contrast(
        "TEXT_PRIMARY on SURFACE_ELEVATED",
        coding_assistant_palette::TEXT_PRIMARY,
        coding_assistant_palette::SURFACE_ELEVATED,
        min_readable,
    );
    for (label, foreground) in [
        ("action", coding_assistant_palette::UI_THEME.accent_primary),
        ("live", coding_assistant_palette::UI_THEME.status_working),
        ("human", coding_assistant_palette::UI_THEME.accent_action),
        ("warning", coding_assistant_palette::UI_THEME.warning),
        ("danger", coding_assistant_palette::UI_THEME.error_fg),
        ("act mode", coding_assistant_palette::UI_THEME.mode_agent),
        ("plan mode", coding_assistant_palette::UI_THEME.mode_plan),
        ("operate", coding_assistant_palette::UI_THEME.mode_operate),
        ("full-access mode", coding_assistant_palette::UI_THEME.mode_yolo),
        ("success", coding_assistant_palette::UI_THEME.success),
    ] {
        assert_min_contrast(
            label,
            foreground,
            coding_assistant_palette::SURFACE_ELEVATED,
            min_readable,
        );
    }
    let light_foregrounds = [
        ("body", coding_assistant_palette::LIGHT_UI_THEME.text_body),
        ("soft", coding_assistant_palette::LIGHT_UI_THEME.text_soft),
        ("muted", coding_assistant_palette::LIGHT_UI_THEME.text_muted),
        ("hint", coding_assistant_palette::LIGHT_UI_THEME.text_hint),
        ("action", coding_assistant_palette::LIGHT_UI_THEME.accent_primary),
        ("live", coding_assistant_palette::LIGHT_UI_THEME.status_working),
        ("human", coding_assistant_palette::LIGHT_UI_THEME.accent_action),
        ("warning", coding_assistant_palette::LIGHT_UI_THEME.warning),
        ("danger", coding_assistant_palette::LIGHT_UI_THEME.error_fg),
        ("act mode", coding_assistant_palette::LIGHT_UI_THEME.mode_agent),
        ("plan mode", coding_assistant_palette::LIGHT_UI_THEME.mode_plan),
        ("operate", coding_assistant_palette::LIGHT_UI_THEME.mode_operate),
        (
            "full-access mode",
            coding_assistant_palette::LIGHT_UI_THEME.mode_yolo,
        ),
        ("success", coding_assistant_palette::LIGHT_UI_THEME.success),
        ("user", coding_assistant_palette::LIGHT_USER_BODY),
    ];
    for (background_name, background) in [
        ("surface", coding_assistant_palette::LIGHT_SURFACE),
        ("panel", coding_assistant_palette::LIGHT_PANEL),
        ("raised", coding_assistant_palette::LIGHT_ELEVATED),
        ("selection", coding_assistant_palette::LIGHT_SELECTION_BG),
        ("reasoning", coding_assistant_palette::LIGHT_REASONING),
        ("success tint", coding_assistant_palette::LIGHT_SUCCESS),
        ("error tint", coding_assistant_palette::LIGHT_ERROR),
    ] {
        for (foreground_name, foreground) in light_foregrounds {
            assert_min_contrast(
                &format!("light {foreground_name} on {background_name}"),
                foreground,
                background,
                min_readable,
            );
        }
    }
    assert_min_contrast(
        "light user row on raised",
        coding_assistant_palette::LIGHT_USER_BODY,
        coding_assistant_palette::LIGHT_ELEVATED,
        min_readable,
    );
    assert_min_contrast(
        "light work-surface success hover on raised",
        coding_assistant_palette::LIGHT_UI_THEME.success,
        coding_assistant_palette::LIGHT_UI_THEME.elevated_bg,
        min_readable,
    );
}
