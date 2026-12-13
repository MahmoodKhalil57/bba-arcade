// The test hooks the host page (packages/web/host.html) puts on `window` for the browser tests.
interface BBATestHooks {
  /** run a page command: `cmd('state')`, `cmd('tp', '1 g 2')`, `cmd('press', 'play')` */
  cmd(name: string, arg?: string): void;
  /** the last payload of every game event, by name (`state`, `ui`, `netstate`, `cmd_error`...) */
  EV: Record<string, any>;
  /** the HUD state the game last published */
  H: Record<string, any>;
  /** the camera: position, yaw, pitch, fov, under water */
  CAMV: Record<string, any>;
  /** `title` or `play` */
  mode: string;
  /** `webgpu` or `webgl2` */
  backend: string;
}
declare var BBATEST: BBATestHooks;
interface Window { BBATEST: BBATestHooks; }
