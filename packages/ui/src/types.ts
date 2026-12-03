/** Shared transport-agnostic domain types consumed by Charon UI components. */

export type Theme = 'light' | 'dark';

export type VerdictDecision = 'allowed' | 'blocked' | 'warning';

export type SessionPhase = 'idle' | 'analyzing' | 'completed' | 'failed';

export type QuarantineStatus = 'none' | 'quarantined' | 'released' | 'deleted';

export interface TechnicalSummary {
  ml_layer_score?: number | null;
  sandbox_layer_iocs?: Record<string, unknown>[] | null;
  sandbox_layer_timeout?: boolean | null;
  llm_layer_malicious?: boolean | null;
}

export interface VerdictMessage {
  job_id: string;
  final_decision: VerdictDecision;
  user_explanation?: string | null;
  technical_summary?: TechnicalSummary | null;
  timestamp: string;
}

export interface SessionFile {
  name: string;
  size: number;
}

export interface AnalysisSnapshot {
  phase: SessionPhase;
  file: SessionFile | null;
  startedAt: number | null;
  verdict: VerdictMessage | null;
  jobId: string | null;
  timedOut: boolean;
  error: string | null;
  quarantineId?: string | null;
  quarantineStatus?: QuarantineStatus;
  releasedPath?: string | null;
}

export interface HistoryEntry {
  name: string;
  decision: VerdictDecision;
  score: number | null;
  time: number;
}

export const IDLE_SNAPSHOT: AnalysisSnapshot = {
  phase: 'idle',
  file: null,
  startedAt: null,
  verdict: null,
  jobId: null,
  timedOut: false,
  error: null,
  quarantineId: null,
  quarantineStatus: 'none',
  releasedPath: null
};
