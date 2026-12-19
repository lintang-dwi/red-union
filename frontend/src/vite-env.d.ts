/// <reference types="vite/client" />

// Ambient fallback so plain TypeScript tooling (IDE language servers without the
// Vue SFC plugin) can resolve `.vue` imports. `vue-tsc` still resolves the real
// component types from the SFC source, so this does not weaken type checking.
declare module "*.vue" {
  import type { DefineComponent } from "vue";
  const component: DefineComponent<Record<string, never>, Record<string, never>, unknown>;
  export default component;
}
