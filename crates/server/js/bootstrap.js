// Bootstrap: import web APIs and set up globals.
// Runs during snapshot creation so everything is ready at zero cost.

// Web API modules -- order matters (dependencies first).
import "ext:deno_webidl/00_webidl.js";
import "ext:deno_web/00_infra.js";
import "ext:deno_web/01_dom_exception.js";
import "ext:deno_web/01_mimesniff.js";
import "ext:deno_web/02_event.js";
import "ext:deno_web/02_structured_clone.js";
import "ext:deno_web/02_timers.js";
import "ext:deno_web/03_abort_signal.js";
import "ext:deno_web/04_global_interfaces.js";
import "ext:deno_web/05_base64.js";
import "ext:deno_web/06_streams.js";
import "ext:deno_web/08_text_encoding.js";
import "ext:deno_web/09_file.js";
import "ext:deno_web/10_filereader.js";
import "ext:deno_web/12_location.js";
import "ext:deno_web/13_message_port.js";
import "ext:deno_web/14_compression.js";
import "ext:deno_web/15_performance.js";
import "ext:deno_web/16_image_data.js";
import "ext:deno_web/00_url.js";
import "ext:deno_web/01_urlpattern.js";
import * as console from "ext:deno_web/01_console.js";
import "ext:deno_web/01_broadcast_channel.js";

// Wire up globalThis.console using core.print as the output function.
// This matches how deno's own bootstrap creates the console instance.
const core = Deno.core;
globalThis.console = new console.Console((msg, level) => {
  core.print(msg + "\n", level > 1);
});
