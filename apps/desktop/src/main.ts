/** Application entry point mounting the Charon desktop window with canonical fonts and tokens. */

import '@charon/ui/fonts.css';
import { createApp } from 'vue';
import App from './App.vue';

createApp(App).mount('#app');
