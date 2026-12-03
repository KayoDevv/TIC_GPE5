<script setup lang="ts">
import type { CharonState } from '../logic/charonState';

withDefaults(defineProps<{ state: CharonState; fullWidth?: boolean }>(), { fullWidth: false });
</script>

<template>
  <div class="popup-shell" :class="[state, { 'full-width': fullWidth }]">
    <div class="frieze" aria-hidden="true" />
    <slot />
  </div>
</template>

<style scoped>
.popup-shell {
  --state-color: var(--idle);
  position: relative;
  width: var(--shell-width);
  padding-bottom: 12px;
  background: var(--card);
  border: 1px solid var(--border);
  box-shadow: var(--shadow);
  overflow: hidden;
}

.popup-shell.full-width {
  width: 100%;
  min-height: 100vh;
  border: none;
  box-shadow: none;
}

.popup-shell.analyzing {
  --state-color: var(--gold);
}

.popup-shell.allowed {
  --state-color: var(--safe);
}

.popup-shell.warning {
  --state-color: var(--warn);
}

.popup-shell.blocked {
  --state-color: var(--danger);
}

/* One gold Greek-key frieze per surface, edge to edge. */
.frieze {
  height: 14px;
  margin-bottom: var(--space-lg);
  background-color: var(--gold);
  mask: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 12 12'%3E%3Cpath d='M0 11 H12 M1.8 11 V1.8 H10.3 V7.3 H5.3 V5 H7.7' fill='none' stroke='%23000' stroke-width='1.6'/%3E%3C/svg%3E")
    repeat-x left bottom / 14px 14px;
}
</style>
