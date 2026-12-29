// Keep legacy read and parity scripts usable on both locally archived trials
// and the integrated optimizer. Always navigate using the player's controls.
export async function openModifiers(panel,button){
  await button.click();
  const dialog=panel.locator(".wo-dialog[open]");
  await dialog.waitFor();
  if(await dialog.evaluate(el=>el.classList.contains("co-dialog"))){
    await panel.locator(".co-header").getByRole("button",{name:"旧版词条对照"}).click({timeout:90000});
  }
  await panel.locator(".wo-dialog:not(.co-dialog)[open]").waitFor();
}
export async function leaveModifiers(panel) {
  await panel.locator(".wo-dialog:not(.co-dialog)").waitFor({state:"detached"});
  const current=panel.locator(".co-dialog");
  if(await current.count())await current.getByRole("button",{name:"关闭",exact:true}).click();
  await panel.locator(".wo-dialog").waitFor({state:"detached"});
}
