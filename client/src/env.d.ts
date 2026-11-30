/// <reference types="vite/client" />

/** Build-time values (plan observability D7). */
interface ImportMetaEnv {
  /** The commit the client was built from; unset in local builds. */
  readonly VITE_BUILD_ID?: string;
}
