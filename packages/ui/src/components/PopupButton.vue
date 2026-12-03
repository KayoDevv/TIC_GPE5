<script setup lang="ts">
export type ButtonVariant = 'primary' | 'secondary' | 'safe' | 'danger';

withDefaults(defineProps<{ variant?: ButtonVariant; disabled?: boolean }>(), {
  variant: 'primary',
  disabled: false
});

defineEmits<{ click: [] }>();
</script>

<template>
  <button
    type="button"
    class="popup-button"
    :class="variant"
    :disabled="disabled"
    @click="$emit('click')"
  >
    <slot />
  </button>
</template>

<style scoped>
.popup-button {
  width: 100%;
  padding: 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  font-family: var(--font-display);
  font-size: var(--text-size-label);
  font-weight: 500;
  letter-spacing: var(--tracking-label);
  text-transform: uppercase;
  color: var(--muted);
  cursor: pointer;
  transition:
    border-color var(--motion-fast),
    color var(--motion-fast),
    background-color var(--motion-fast);
}

.popup-button.primary {
  border-color: var(--gold);
  color: var(--accent-text);
}

.popup-button.safe {
  border-color: var(--safe);
  background: var(--safe-bg);
  color: var(--safe);
}

.popup-button.danger {
  border-color: var(--danger);
  background: var(--danger-bg);
  color: var(--danger);
}

.popup-button:hover:not(:disabled) {
  border-color: var(--gold);
  color: var(--accent-text);
}

.popup-button.safe:hover:not(:disabled) {
  border-color: var(--safe);
  color: var(--safe);
}

.popup-button.danger:hover:not(:disabled) {
  border-color: var(--danger);
  color: var(--danger);
}

.popup-button:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}
</style>
