/// <reference types="svelte" />
/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** "1" in mock mode (.env.mock). */
  readonly VITE_MOCK_BACKEND?: string;
}
