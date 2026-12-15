// @vitest-environment jsdom
import { describe, it, expect } from "vitest";
import { mount } from "@vue/test-utils";
import RuAlert from "./RuAlert.vue";

describe("RuAlert", () => {
  it("renders status role for success and alert role for error", () => {
    const ok = mount(RuAlert, { props: { variant: "success", message: "Saved" } });
    expect(ok.find('[role="status"]').text()).toBe("Saved");

    const err = mount(RuAlert, { props: { variant: "error", message: "Failed" } });
    expect(err.find('[role="alert"]').text()).toBe("Failed");

    const empty = mount(RuAlert, { props: { variant: "error", message: null } });
    expect(empty.html()).toBe("<!--v-if-->");
  });
});
