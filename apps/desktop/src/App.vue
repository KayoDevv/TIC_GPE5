<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  AnalysisErrorPanel,
  AnalysisProgress,
  AnalysisTabs,
  FileDropZone,
  HistoryPanel,
  PopupFooter,
  PopupHeader,
  PopupShell,
  VerdictPanel,
  buildVerdictDetails,
  presentSnapshot,
  snapshotState,
  type AnalysisTabKey,
  type SessionPhase
} from '@charon/ui';
import { useDesktopSession } from './bridge/useDesktopSession';

const STATUS_LABELS: Record<SessionPhase, string> = {
  idle: 'Standby',
  analyzing: 'Scanning',
  completed: 'Complete',
  failed: 'Failed'
};

const {
  jobs,
  activeSnapshot,
  history,
  theme,
  watcherEnabled,
  appVersion,
  draggingExternal,
  progressRatio,
  selectJob,
  toggleTheme,
  toggleWatcher,
  hideWindow,
  analyseFile,
  allowAnyway,
  deleteFile,
  openFile,
  revealFile,
  resetActive
} = useDesktopSession();

const activeTab = ref<AnalysisTabKey>('analysis');

const charonState = computed(() => snapshotState(activeSnapshot.value));
const statusLabel = computed(() => STATUS_LABELS[activeSnapshot.value.phase]);
const verdictPresentation = computed(() => presentSnapshot(activeSnapshot.value));
const verdictDetails = computed(() =>
  buildVerdictDetails(activeSnapshot.value.verdict?.technical_summary)
);
const isQuarantined = computed(() => activeSnapshot.value.quarantineStatus === 'quarantined');
const canOpenReleasedFile = computed(
  () =>
    activeSnapshot.value.quarantineStatus === 'released' &&
    Boolean(activeSnapshot.value.releasedPath)
);
const footerStatus = computed(() =>
  watcherEnabled.value ? 'Protection active' : 'Protection paused'
);
</script>

<template>
  <main class="desktop-app">
    <PopupShell :state="charonState" full-width>
      <PopupHeader
        :state="charonState"
        :status-label="statusLabel"
        :theme="theme"
        @toggle-theme="toggleTheme"
        @close="hideWindow"
      />

      <div class="protection-bar">
        <span class="protection-dot" :class="{ active: watcherEnabled }" />
        <span class="protection-text">
          {{ watcherEnabled ? 'Watching PDF downloads' : 'Download watching paused' }}
        </span>
        <button type="button" class="protection-toggle" @click="toggleWatcher">
          {{ watcherEnabled ? 'Pause' : 'Resume' }}
        </button>
      </div>

      <AnalysisTabs v-model:active-tab="activeTab" />

      <div v-if="jobs.length > 1 && activeTab === 'analysis'" class="job-strip" role="list">
        <button
          v-for="job in jobs"
          :key="job.jobId ?? job.quarantineId ?? job.file?.name"
          type="button"
          class="job-pill"
          :class="[
            snapshotState(job),
            {
              selected:
                (job.jobId ?? job.quarantineId) ===
                (activeSnapshot.jobId ?? activeSnapshot.quarantineId)
            }
          ]"
          @click="selectJob(job.jobId ?? job.quarantineId ?? '')"
        >
          {{ job.file?.name ?? 'Pending PDF' }}
        </button>
      </div>

      <div class="body">
        <template v-if="activeTab === 'analysis'">
          <FileDropZone
            v-if="activeSnapshot.phase === 'idle'"
            :dragging-external="draggingExternal"
            idle-message="downloads are scanned automatically, or drop a PDF here."
            @select="analyseFile"
          />

          <AnalysisProgress
            v-else-if="activeSnapshot.phase === 'analyzing' && activeSnapshot.file"
            :file-name="activeSnapshot.file.name"
            :progress-ratio="progressRatio"
          />

          <VerdictPanel
            v-else-if="activeSnapshot.phase === 'completed' && verdictPresentation"
            :presentation="verdictPresentation"
            :file="activeSnapshot.file"
            :details="verdictDetails"
            :job-id="activeSnapshot.jobId"
            :quarantined="isQuarantined"
            :can-open-file="canOpenReleasedFile"
            @allow-anyway="allowAnyway"
            @delete-file="deleteFile"
            @open-file="openFile"
            @reveal-file="revealFile"
            @restart="resetActive"
          />

          <AnalysisErrorPanel
            v-else-if="activeSnapshot.phase === 'failed' && activeSnapshot.error"
            :message="activeSnapshot.error"
            @retry="resetActive"
            @restart="resetActive"
          />
        </template>

        <HistoryPanel v-else :entries="history" />
      </div>

      <PopupFooter :version="appVersion" :status-text="footerStatus" />
    </PopupShell>
  </main>
</template>

<style scoped>
.desktop-app {
  width: 100%;
  min-height: 100vh;
  background: var(--card);
}

.protection-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: var(--space-md) var(--space-xl) 0;
  padding: 7px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--card-2);
}

.protection-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--idle);
}

.protection-dot.active {
  background: var(--safe);
}

.protection-text {
  flex: 1;
  font-family: var(--font-mono);
  font-size: 9.5px;
  color: var(--text-2);
}

.protection-toggle {
  font-family: var(--font-display);
  font-size: 9px;
  letter-spacing: var(--tracking-label);
  text-transform: uppercase;
  color: var(--accent-text);
  cursor: pointer;
}

.job-strip {
  display: flex;
  gap: 6px;
  margin: 0 var(--space-xl) var(--space-md);
  overflow-x: auto;
}

.job-pill {
  max-width: 150px;
  padding: 4px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--card-2);
  font-family: var(--font-mono);
  font-size: 9.5px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--muted);
  cursor: pointer;
}

.job-pill.selected {
  border-color: var(--gold);
  color: var(--text);
}

.job-pill.warning {
  border-color: var(--warn);
}

.job-pill.blocked {
  border-color: var(--danger);
}

.body {
  min-height: 140px;
  padding: 0 var(--space-xl);
}
</style>
