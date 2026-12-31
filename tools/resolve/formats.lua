-- Runs inside Resolve, for the trial of the formats: imports each clip, exports it to ProRes,
-- and notes what Resolve saw. tools/resolve/inside.sh then measures each export.
local out = io.open("/tmp/results/script.txt", "w")
local function say(...) out:write(table.concat({...}, "|"), "\n") out:flush() end
local app = resolve or Resolve()
local project = app:GetProjectManager():GetCurrentProject()
local pool = project:GetMediaPool()

for name, extension in pairs(project:GetRenderFormats()) do
  local codecs = {}
  for label in pairs(project:GetRenderCodecs(extension) or {}) do codecs[#codecs + 1] = label end
  table.sort(codecs)
  say("WRITES", name, extension, table.concat(codecs, ", "))
end

local function export(name, clip)
  local timeline = pool:CreateTimelineFromClips(name, {clip})
  if not timeline then return "no timeline" end
  project:SetCurrentTimeline(timeline)
  project:SetRenderSettings({TargetDir = "/home/tester/Videos", CustomName = name:gsub("%.", "_")})
  project:SetCurrentRenderFormatAndCodec("mov", "ProRes422HQ")
  local job = project:AddRenderJob()
  project:StartRendering(job)
  local waits = 0
  while project:IsRenderingInProgress() and waits < 40 do bmd.wait(0.25) waits = waits + 1 end
  if waits == 40 then project:StopRendering() end
  local status = project:GetRenderJobStatus(job)
  return tostring(status and status.JobStatus)
end

app:OpenPage("deliver")
for path in io.popen("ls /tmp/clips/*"):lines() do
  local name = path:match("([^/]+)$")
  local clips = pool:ImportMedia({path})
  local clip = clips and clips[1]
  if clip then
    say("READ", name, tostring(clip:GetClipProperty("Video Codec")), tostring(clip:GetClipProperty("Audio Codec")), export(name, clip))
  else
    say("READ", name, "refused")
  end
end
say("END")
out:close()
