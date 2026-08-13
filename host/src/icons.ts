/**
 * Desktop-style icon set (Material Design Icons).
 * Solid / concrete glyphs — intentionally not Fluent thin outlines.
 */
export const icons = {
  // chrome / brand
  brand: "mdi:memory",
  close: "mdi:close",
  dismiss: "mdi:close",

  // toolbar
  open: "mdi:folder-open",
  save: "mdi:content-save",
  detect: "mdi:crosshairs",
  findChip: "mdi:database-search",
  auto: "mdi:play-circle",
  blank: "mdi:file-search",
  erase: "mdi:eraser",
  program: "mdi:upload",
  read: "mdi:download",
  verify: "mdi:check-circle-outline",
  stop: "mdi:stop-circle",
  options: "mdi:tune-variant",
  connect: "mdi:usb",
  disconnect: "mdi:lan-disconnect",

  // tabs / views
  tabProgrammer: "mdi:memory",
  tabProject: "mdi:view-list",
  tabTools: "mdi:wrench",
  project: "mdi:view-list",

  // chevrons / chrome chrome
  chevronDown: "mdi:chevron-down",
  chevronUp: "mdi:chevron-up",
  chevronRight: "mdi:chevron-right",

  // status / feedback
  info: "mdi:information",
  warning: "mdi:alert",
  error: "mdi:alert-circle",
  success: "mdi:check-circle",
  refresh: "mdi:refresh",
  spinning: "mdi:loading",

  // stages
  stagePending: "mdi:circle-outline",
  stageRunning: "mdi:loading",
  stageSuccess: "mdi:check-circle",
  stageFailed: "mdi:alert-circle",
  stageCancelled: "mdi:close-circle",
  stageSkipped: "mdi:minus-circle-outline",

  // panels / actions
  settings: "mdi:cog",
  target: "mdi:crosshairs",
  nand: "mdi:grid",
  scan: "mdi:scanner",
  search: "mdi:magnify",
  add: "mdi:plus",
  delete: "mdi:trash-can-outline",
  documentAdd: "mdi:file-plus",
  documentData: "mdi:file-document-outline",
  documentDown: "mdi:file-download-outline",
  export: "mdi:export",
  fill: "mdi:format-color-fill",
  goto: "mdi:cursor-move",
  shield: "mdi:shield-check",
  play: "mdi:play-circle",
  playOutline: "mdi:play-circle-outline",
  restore: "mdi:restore",
  measure: "mdi:speedometer",
  pulse: "mdi:pulse",
  sync: "mdi:sync",
  optionsSmall: "mdi:tune",

  // themes / about
  themeLight: "mdi:white-balance-sunny",
  themeDark: "mdi:moon-waning-crescent",
  themeSystem: "mdi:monitor",
  help: "mdi:book-open-page-variant",
} as const;

export type AppIcon = (typeof icons)[keyof typeof icons];
