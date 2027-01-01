// Use the renderer's existing React, translations, file icons and notification IPC.
function __hcMiDropCard(record, ref, title, description, Icon, fraction) {
  const h = e.createElement, api = u.adaptiveNotification;
  const {id, input} = record;
  const phase = input.metadata?.phase;
  const terminal = ["completed", "failed", "rejected", "cancelled"].includes(phase);
  const value = Number.isFinite(fraction) ? Math.min(1, Math.max(0, fraction)) : 0;
  const thumbnail = input.thumbnailIcon || (!Icon && input.icon);
  const buttons = (input.actions || []).map(action => ({
    ...action, text: action.id === "reveal" ? _.t("showInFolder") : w(action.label, action.labelKey)
  })).filter(action => action.text);
  // Put affirmative actions on the right. Hide is independent of cancelling a transfer.
  const affirmative = action => ["open", "accept", "join"].includes(action.id);
  buttons.sort((a, b) => Number(affirmative(a)) - Number(affirmative(b)));

  return h("article", {
    ref, className: "hc-midrop", "data-testid": "adaptive-notification-card",
    "data-visual-style": "linux", "data-phase": phase,
    onMouseEnter: () => api.setHoverPaused?.(id, true),
    onMouseLeave: () => api.setHoverPaused?.(id, false)
  },
    h("style", null, __HC_MIDROP_CSS__),
    h("header", null,
      input.badgeIcon && h("img", {src: input.badgeIcon, alt: "", "data-testid": "adaptive-notification-badge-icon"}),
      h("span", null, _.t("interconnectFileTransferTitle")),
      input.timestamp && h("time", null, input.timestamp),
      (terminal || !buttons.length) && h("button", {type: "button", className: "hc-midrop-close",
        "aria-label": _.t("close"), onClick: () => api.close?.(id, "close-button")}, h(K, {"aria-hidden": true}))),
    h("div", {className: "hc-midrop-row", "data-testid": "adaptive-notification-content"},
      h("div", {className: "hc-midrop-icon", "aria-hidden": true},
        thumbnail ? h("img", {src: thumbnail, alt: "", "data-testid": "adaptive-notification-thumbnail-icon"})
          : Icon ? h(Icon, {"data-testid": "adaptive-notification-file-type-icon", "data-icon-kind": input.iconKind})
          : h("span", null, z(input.iconKind))),
      h("div", {className: "hc-midrop-copy"},
        title && h("strong", {title}, title),
        description && h(title ? "p" : "strong", {title: description,
          "data-testid": "adaptive-notification-description"}, description)),
      input.progress && h("span", {className: "hc-midrop-percent"}, Math.round(value * 100) + "%")),
    input.progress && h("progress", {value, max: 1, "aria-label": title || description}),
    input.checkbox && h("label", null,
      h("input", {type: "checkbox", defaultChecked: input.checkbox.checked}), input.checkbox.label),
    buttons.length > 0 && h("footer", null, buttons.map(action => h("button", {
      type: "button", key: action.id, "data-action": action.id,
      className: affirmative(action) ? "hc-midrop-primary" : "",
      onClick: () => action.behavior === "hide" ? api.hide?.(id) : api.close?.(id, "action:" + action.id)
    }, action.text)))
  );
}
