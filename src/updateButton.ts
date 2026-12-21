const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;

/** The tab bar's update button: hidden until a check finds a version. */
export class UpdateButton {
  readonly button = document.createElement("button");

  constructor(
    private check: () => Promise<string | null>,
    private install: () => Promise<void>,
  ) {
    this.button.className = "tab-update";
    this.button.hidden = true;
    this.button.addEventListener("click", () => void this.click());
  }

  /** Checks now and every 6 hours. */
  watch(): void {
    void this.refresh();
    setInterval(() => void this.refresh(), CHECK_EVERY_MS);
  }

  /** Shows "Update to v<version>", or hides the button when there is none.
   *  A failed install's "retry" stays until a check says otherwise. */
  async refresh(): Promise<void> {
    const version = await this.check();
    this.button.hidden = !version;
    if (version) this.button.textContent = `Update to v${version}`;
  }

  /** Installs and restarts; on a failure the button offers a retry. */
  async click(): Promise<void> {
    this.button.disabled = true;
    try {
      await this.install();
    } catch {
      this.button.textContent = "Update failed — retry";
      this.button.disabled = false;
    }
  }
}
