/** Public entry point exporting Charon design-system types, logic and Vue 3 components. */

export {
  IDLE_SNAPSHOT,
  type AnalysisSnapshot,
  type HistoryEntry,
  type QuarantineStatus,
  type SessionFile,
  type SessionPhase,
  type TechnicalSummary,
  type Theme,
  type VerdictDecision,
  type VerdictMessage
} from './types';

export { ANALYSIS_TABS, type AnalysisTab, type AnalysisTabKey } from './logic/analysisTabs';
export {
  iconFileStem,
  snapshotState,
  toolbarIconPaths,
  type CharonState
} from './logic/charonState';
export { formatFileSize } from './logic/fileSize';
export { PIPELINE_LAYERS } from './logic/pipelineLayers';
export {
  TIMEOUT_PRESENTATION,
  buildVerdictDetails,
  hasVerdictDetails,
  presentSnapshot,
  presentVerdict,
  type IndicatorRow,
  type SummaryBadge,
  type SummaryMetric,
  type VerdictDetails,
  type VerdictPresentation,
  type VerdictTone
} from './logic/verdictPresentation';

export { default as CharonGlyph } from './icons/CharonGlyph.vue';
export { default as AnalysisErrorPanel } from './components/AnalysisErrorPanel.vue';
export { default as AnalysisProgress } from './components/AnalysisProgress.vue';
export { default as AnalysisTabs } from './components/AnalysisTabs.vue';
export { default as FileDropZone } from './components/FileDropZone.vue';
export { default as HistoryPanel } from './components/HistoryPanel.vue';
export { default as PopupButton } from './components/PopupButton.vue';
export { default as PopupFooter } from './components/PopupFooter.vue';
export { default as PopupHeader } from './components/PopupHeader.vue';
export { default as PopupShell } from './components/PopupShell.vue';
export { default as VerdictPanel } from './components/VerdictPanel.vue';
