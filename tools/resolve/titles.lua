-- Runs inside Resolve, for the trial of the titles: one title in each language of Pixodrome, with
-- the font that Resolve chooses, then with Noto Sans CJK for Chinese, Japanese and Korean.
local out = io.open("/tmp/results/script.txt", "w")
local function say(...) out:write(table.concat({...}, "|"), "\n") out:flush() end
local app = resolve or Resolve()
local project = app:GetProjectManager():GetCurrentProject()
local pool = project:GetMediaPool()
local titles = {
  {"en", "English quick fox"}, {"de", "Deutsch ß ÄÖÜ"}, {"es", "Español ñ ¿Qué?"}, {"fr", "Français Œuvre ç"},
  {"pl", "Polski żółć ęąśń"}, {"pt_BR", "Português ção ã"}, {"ru", "Русский Съешь ещё"}, {"tr", "Türkçe ğ ı İ ş"},
  {"zh_CN", "简体中文 视频剪辑"}, {"ja", "日本語 ビデオ編集"}, {"ko", "한국어 영상 편집"},
  {"zh_CN-noto", "简体中文 视频剪辑", "Noto Sans CJK SC"}, {"ja-noto", "日本語 ビデオ編集", "Noto Sans CJK JP"},
  {"ko-noto", "한국어 영상 편집", "Noto Sans CJK KR"},
}
app:OpenPage("edit")
for _, title in ipairs(titles) do
  local name, text, wanted = title[1], title[2], title[3]
  local timeline = pool:CreateEmptyTimeline(name)
  project:SetCurrentTimeline(timeline)
  local item = timeline:InsertFusionTitleIntoTimeline("Text+")
  local font = "none"
  for _, tool in pairs(item:GetFusionCompByIndex(1):GetToolList(false, "TextPlus")) do
    tool:SetInput("StyledText", text)
    if wanted then tool:SetInput("Font", wanted) tool:SetInput("Style", "Regular") end
    font = tostring(tool:GetInput("Font"))
  end
  timeline:SetCurrentTimecode("01:00:02:00")
  bmd.wait(1.5)
  say("TITLE", name, font, tostring(project:ExportCurrentFrameAsStill("/tmp/results/title-" .. name .. ".png")))
end
say("END")
out:close()
