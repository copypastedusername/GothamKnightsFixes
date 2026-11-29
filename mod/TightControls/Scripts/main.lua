-- TightControls: control fixes for Gotham Knights (UE4SS Lua mod).
-- Settings are read from tune.txt next to this mod's Scripts folder.
local TAG = "[TightControls] "
VERSION = "1.0.0"
local function log(s) print(TAG .. tostring(s) .. "\n") end

-- ===================== Tunables =====================
-- Defaults; overridden live by Mods/TightControls/tune.txt (key = value, re-read every second).
-- folder of this mod, derived from the path of this script (".../Mods/TightControls/Scripts/main.lua")
local function detectModDir()
  -- level 1 = this function (do not wrap in pcall: that would make level 1 the C pcall)
  local info = debug and debug.getinfo and debug.getinfo(1, "S")
  local src = info and info.source or ""
  src = src:gsub("^@", ""):gsub("\\", "/")
  local dir = src:match("^(.*)/Scripts/[^/]*$")
  return dir and (dir .. "/") or "Mods/TightControls/"
end
local MOD_DIR = detectModDir()
local TUNE_FILE = MOD_DIR .. "tune.txt"
local TUNE = {
  -- which fixes are active (1 = on, 0 = stock); the installer sets these from its checkboxes
  cameraFix = 1,
  movementFix = 1,
  turn180Fix = 1,
  bikeFix = 1,
  -- camera (CameraConfig.Data.DefaultControlData), higher = snappier, never below stock
  orbitRotationLag = 1000.0, -- stock 10; 1000 = no look lag at any fps
  rawMouse = 1,              -- 1: no FOV-scaled mouse, no mouse smoothing, flat aim acceleration
  pivotLagH = 20.0,          -- stock 7
  pivotLagV = 15.0,          -- stock 5
  -- movement (MHeroLocomotionConfig)
  turnRateMult = 2.0,        -- MaxAngVelocity curve x (stock 217..650 deg/s)
  turnSpeedScalingMin = 1.0, -- AngVelocityScaling floor (stock 0.3..1.0)
  inputSmoothing = 1.0,      -- InputSmoothingCurve flat value (stock 1.0 -> 0.5)
  stopBuffer = 0.05,         -- StopRequestBufferTime (stock 0.1)
  bankIn = 0.3,              -- BankingBlendInTime (stock 0.65)
  bankOut = 0.2,             -- BankingBlendOutTime (stock 0.4)
  turnTimeDilation = 1.0,    -- hero time scale during the 180-turn state (1.0 = off)
  turnTailTime = 0.6,        -- also dilate this long after the turn while the hero is still slow
  turnAnimSpeed = 1.5,       -- playback speed of running 135/180 turn animations (1.0 = stock)
  turnStartFrames = 1,       -- 180 turn start delay in 30 fps frames (TurnDetectionTime, stock 7)
  bikeSpeedMult = 1.15,      -- LOCAL player's Batcycle: MaxSpeed, TargetMaxSpeed, TurnSpeedCeiling (stock 2000)
  bikeAccelMult = 1.4,       -- LOCAL player's Batcycle: AccelerationBySpeed (stock 1600 -> 400)
}
-- any "cfg.<Field> = number" line in tune.txt sets that scalar on MHeroLocomotionConfig
local cfgOverrides = {}

local SCAN_INTERVAL_MS = 3000
local IDLE_SCANS_BEFORE_SLEEP = 3 -- stop scanning after this many scans that found nothing new
local TUNE_POLL_MS = 1000

-- ===================== Camera tightening =====================
local cameraEnabled = true
local camOriginals = {} -- fullName -> { cfg, yaw, pitch, ph, pv }

local function controlData(cfg) return cfg.Data.DefaultControlData end

local function rememberCamera(cfg)
  local key = cfg:GetFullName()
  if camOriginals[key] then return false end
  local cd = controlData(cfg)
  camOriginals[key] = {
    cfg = cfg,
    yaw = cd.OrbitRotationData.CameraOrbitYawRotationLagSpeed,
    pitch = cd.OrbitRotationData.CameraOrbitPitchRotationLagSpeed,
    ph = cd.PivotDataHorizontal.DefaultPivotLagSpeed,
    pv = cd.PivotDataVertical.DefaultPivotLagSpeed,
  }
  return true
end

local function writeCamera(e, tight)
  tight = tight and TUNE.cameraFix == 1
  if not e.cfg:IsValid() then return false end
  local cd = controlData(e.cfg)
  local orbit, ph, pv = cd.OrbitRotationData, cd.PivotDataHorizontal, cd.PivotDataVertical
  orbit.CameraOrbitYawRotationLagSpeed = tight and math.max(e.yaw, TUNE.orbitRotationLag) or e.yaw
  orbit.CameraOrbitPitchRotationLagSpeed = tight and math.max(e.pitch, TUNE.orbitRotationLag) or e.pitch
  ph.DefaultPivotLagSpeed = tight and math.max(e.ph, TUNE.pivotLagH) or e.ph
  pv.DefaultPivotLagSpeed = tight and math.max(e.pv, TUNE.pivotLagV) or e.pv
  return true
end

local function scanCameraConfigs()
  local added = 0
  for _, cfg in ipairs(FindAllOf("CameraConfig") or {}) do
    if cfg:IsValid() then
      local ok, isNew = pcall(rememberCamera, cfg)
      if ok and isNew then
        added = added + 1
        if cameraEnabled then pcall(writeCamera, camOriginals[cfg:GetFullName()], true) end
      end
    end
  end
  if added > 0 then
    log("camera configs patched: +" .. added)
    pcall(applyRawMouse)
  end
  return added
end

local function applyCamera()
  pcall(applyRawMouse)
  local n = 0
  for _, e in pairs(camOriginals) do
    local ok, done = pcall(writeCamera, e, cameraEnabled)
    if ok and done then n = n + 1 end
  end
  return n
end

-- ===================== Raw mouse =====================
-- UE4 scales mouse look by FOV (bEnableFOVScaling, FOVScale 0.0111) and camera FOV differs per
-- camera config, so sensitivity drifted between states. The WB camera also accelerates look input
-- with /Game/Camera/Configs_Common/Curves/DefaultAimAcceleration (x1.0 -> x1.25 over 0.5 s).
-- rawMouse = 1 turns both off (mouse smoothing is already off in this game, forced off anyway).
local AIM_ACCEL_PATH = "/Game/Camera/Configs_Common/Curves/DefaultAimAcceleration.DefaultAimAcceleration"
local rawStock = nil

local function applyRawMouse()
  local raw = TUNE.rawMouse == 1
  local is = StaticFindObject("/Script/Engine.Default__InputSettings")
  if is ~= nil and is:IsValid() then
    if rawStock == nil then rawStock = { fov = is.bEnableFOVScaling, smooth = is.bEnableMouseSmoothing } end
    is.bEnableFOVScaling = (not raw) and rawStock.fov
    is.bEnableMouseSmoothing = (not raw) and rawStock.smooth
  end
  local acc = StaticFindObject(AIM_ACCEL_PATH)
  if acc == nil or not acc:IsValid() then return false end
  rawStock = rawStock or {}
  rawStock.accel = rawStock.accel or {}
  acc.FloatCurve.Keys:ForEach(function(i, e)
    local k = e:get()
    if rawStock.accel[i] == nil then rawStock.accel[i] = k.Value end
    k.Value = raw and 1.0 or rawStock.accel[i]
  end)
  return true
end

-- ===================== Movement tightening =====================
local moveEnabled = true
local moveConfigs = {} -- fullName -> { cfg, key, patches }

local function resolveCurve(runtimeCurve)
  local ext = runtimeCurve.ExternalCurve
  if ext ~= nil and ext:IsValid() then return ext.FloatCurve, ext:GetFName():ToString() end
  return runtimeCurve.EditorCurveData, "inline"
end

local function curveValues(cfg, field)
  local rc = resolveCurve(cfg[field])
  local vals = {}
  rc.Keys:ForEach(function(_, elem) table.insert(vals, elem:get().Value) end)
  return vals
end

local function setCurveValues(cfg, field, vals)
  local rc = resolveCurve(cfg[field])
  rc.Keys:ForEach(function(i, elem)
    if vals[i] ~= nil then elem:get().Value = vals[i] end
  end)
end

-- patches capture stock values once; apply() always uses the current TUNE values
local function curvePatch(cfg, field, transform)
  local orig = curveValues(cfg, field)
  return {
    apply = function()
      local t = {}
      for i, v in ipairs(orig) do t[i] = transform(v) end
      setCurveValues(cfg, field, t)
    end,
    restore = function() setCurveValues(cfg, field, orig) end,
  }
end

local function scalarPatch(cfg, field, valueFn)
  local orig = cfg[field]
  return {
    apply = function() cfg[field] = valueFn() end,
    restore = function() cfg[field] = orig end,
  }
end

local function buildMovePatches(cfg)
  local list = {
    curvePatch(cfg, "AngularVelocityLimitCurve", function(v) return v * TUNE.turnRateMult end),
    curvePatch(cfg, "AngularVelocitySpeedScalingCurve", function(v) return math.max(v, TUNE.turnSpeedScalingMin) end),
    curvePatch(cfg, "InputSmoothingCurve", function(_) return TUNE.inputSmoothing end),
    scalarPatch(cfg, "StopRequestBufferTime", function() return TUNE.stopBuffer end),
    scalarPatch(cfg, "BankingBlendInTime", function() return TUNE.bankIn end),
    scalarPatch(cfg, "BankingBlendOutTime", function() return TUNE.bankOut end),
  }
  for _, p in ipairs(list) do p.group = "move" end
  local turn = scalarPatch(cfg, "TurnDetectionTime", function() return TUNE.turnStartFrames end)
  turn.group = "turn180"
  table.insert(list, turn)
  return list
end

local overrideStock = {} -- cfgKey -> { field -> stock value }

local function applyOverrides(entry, enabled)
  local cfg = entry.cfg
  local stock = overrideStock[entry.key] or {}
  overrideStock[entry.key] = stock
  for field, value in pairs(cfgOverrides) do
    local ok, cur = pcall(function() return cfg[field] end)
    if ok and type(cur) == "number" then
      if stock[field] == nil then stock[field] = cur end
      cfg[field] = enabled and value or stock[field]
    else
      log("tune: unknown or non-numeric cfg field " .. field)
    end
  end
  -- fields removed from tune.txt go back to stock
  for field, v in pairs(stock) do
    if cfgOverrides[field] == nil then
      cfg[field] = v
      stock[field] = nil
    end
  end
end

local function groupOn(group)
  if not moveEnabled then return false end
  if group == "turn180" then return TUNE.turn180Fix == 1 end
  return TUNE.movementFix == 1
end

local function applyMovementEntry(entry)
  for _, p in ipairs(entry.patches) do
    local ok, err = pcall(groupOn(p.group) and p.apply or p.restore)
    if not ok then log("move patch error: " .. tostring(err)) end
  end
  local ok, err = pcall(applyOverrides, entry, moveEnabled)
  if not ok then log("override error: " .. tostring(err)) end
end

local function scanMovementConfigs()
  local added = 0
  for _, cfg in ipairs(FindAllOf("MHeroLocomotionConfig") or {}) do
    if cfg:IsValid() then
      local key = cfg:GetFullName()
      if not key:find("Default__") and moveConfigs[key] == nil then
        local ok, patches = pcall(buildMovePatches, cfg)
        if not ok then
          log("movement config read failed: " .. tostring(patches))
          patches = {}
        end
        moveConfigs[key] = { cfg = cfg, key = key, patches = patches }
        applyMovementEntry(moveConfigs[key])
        added = added + 1
        log("movement config patched: " .. key)
      end
    end
  end
  return added
end

local function applyMovement()
  local n = 0
  for _, entry in pairs(moveConfigs) do
    applyMovementEntry(entry)
    n = n + 1
  end
  return n
end

-- ===================== Running turn animation speed =====================
-- Run_[Combat_]Turn_{Lt,Rt}{135,180}_To_Run_* (+ weapon sub-anims). Stock 180 turn: 1.03 s @30 fps
-- with the hero standing still 0.37-0.57 s. Scale OriginalFrameRate up and every time value down.
local turnAnims = {} -- fullName -> { anim, fps, dur, ev = {{ev,t,d}}, sync = {t} }

local function isRunTurnAnim(full)
  return full:find("/MH/") and full:find("/Run/") and full:find("Turn_") and full:find("_To_Run_")
end

local function captureTurnAnim(a)
  local o = { anim = a, fps = a.OriginalFrameRate, dur = a.Duration, ev = {}, sync = {} }
  a.Events:ForEach(function(i, e)
    local ev = e:get()
    if ev:IsValid() then o.ev[i] = { ev = ev, t = ev.StartTime, d = ev.Duration } end
  end)
  a.SyncPoints:ForEach(function(i, e) o.sync[i] = e:get().Time end)
  return o
end

local function applyTurnAnim(o)
  local a = o.anim
  if not a:IsValid() then return false end
  local speed = (moveEnabled and TUNE.turn180Fix == 1) and TUNE.turnAnimSpeed or 1.0
  a.OriginalFrameRate = o.fps * speed
  a.Duration = o.dur / speed
  for _, e in pairs(o.ev) do
    if e.ev:IsValid() then
      e.ev.StartTime = e.t / speed
      e.ev.Duration = e.d / speed
    end
  end
  a.SyncPoints:ForEach(function(i, e)
    if o.sync[i] then e:get().Time = o.sync[i] / speed end
  end)
  return true
end

local function scanTurnAnims()
  local added = 0
  for _, a in ipairs(FindAllOf("FnxAnimation") or {}) do
    if a:IsValid() then
      local key = a:GetFullName()
      if turnAnims[key] == nil and isRunTurnAnim(key) then
        local ok, o = pcall(captureTurnAnim, a)
        if ok then
          turnAnims[key] = o
          pcall(applyTurnAnim, o)
          added = added + 1
        end
      end
    end
  end
  if added > 0 then log("turn anims patched: +" .. added) end
  return added
end

local function applyTurnAnims()
  local n = 0
  for _, o in pairs(turnAnims) do
    local ok, done = pcall(applyTurnAnim, o)
    if ok and done then n = n + 1 end
  end
  return n
end

-- ===================== Batcycle speed (local player's bike only) =====================
-- Shared assets (/Game/Player/Batcycle/BatcycleConfig, BatcycleWheelieConfig) stay stock. Each bike
-- reads its configs from its own list (MPawn.Configs = MGameplayConfigContainer.Configs,
-- bike+0x3A0), so the local player's bike gets private copies (StaticConstructObject with the
-- shared asset as template) and only those are scaled. Teammates' bikes keep the stock configs.
--   ride:    speed = min(TargetMaxSpeed(gas), TurnSpeedCeiling(steer)), TurnSpeedCeiling is the cap
--   wheelie: stock MaxSpeed 1800 (slower than riding); matched to the boosted ride speed, and the
--            AccelerationBySpeed speed breakpoints are stretched so acceleration does not die early
local BIKE_POLL_MS = 2000
local PC_RETRY_TICKS = 5          -- FindAllOf costs ~16 ms: look for the local PC at most every 10 s

local cachedPC = nil
local pcRetry = 0
local bikeStock = {}   -- class name -> stock values captured from the shared asset
local bikeCopies = {}  -- class name -> private copy on the current local bike

local function getLocalPC()
  if cachedPC ~= nil and cachedPC:IsValid() then return cachedPC end
  if pcRetry > 0 then pcRetry = pcRetry - 1 return nil end
  pcRetry = PC_RETRY_TICKS
  for _, p in ipairs(FindAllOf("PlayerController") or {}) do
    if p:IsValid() then
      local ok, isLocal = pcall(function() return p:IsLocalController() end)
      if ok and isLocal then cachedPC = p return p end
    end
  end
  return nil
end

local function curveKeys(cfg, field)
  local keys = {}
  cfg[field].EditorCurveData.Keys:ForEach(function(_, e)
    local k = e:get()
    table.insert(keys, { t = k.Time, v = k.Value })
  end)
  return keys
end

-- timeScale stretches the key times (x axis), valueScale scales the key values
local function setCurve(cfg, field, stock, valueScale, timeScale)
  cfg[field].EditorCurveData.Keys:ForEach(function(i, e)
    local s = stock[i]
    if s then
      local k = e:get()
      k.Value = s.v * valueScale
      if timeScale then k.Time = s.t * timeScale end
    end
  end)
end

-- effective multipliers: 1.0 when the Batcycle fix is switched off
local function bikeSpeedMult() return TUNE.bikeFix == 1 and TUNE.bikeSpeedMult or 1.0 end
local function bikeAccelMult() return TUNE.bikeFix == 1 and TUNE.bikeAccelMult or 1.0 end

local rideSpeed -- forward declaration (wheelie matches the boosted ride speed)

local BIKE_SPECS = {
  MBatcycleConfig = {
    copyName = "BatcycleConfig_TightControls",
    capture = function(c)
      return { MaxSpeed = c.MaxSpeed, TargetMaxSpeed = curveKeys(c, "TargetMaxSpeed"),
               TurnSpeedCeiling = curveKeys(c, "TurnSpeedCeiling"),
               AccelerationBySpeed = curveKeys(c, "AccelerationBySpeed") }
    end,
    apply = function(c, s)
      local m = bikeSpeedMult()
      c.MaxSpeed = s.MaxSpeed * m
      setCurve(c, "TargetMaxSpeed", s.TargetMaxSpeed, m)
      setCurve(c, "TurnSpeedCeiling", s.TurnSpeedCeiling, m)
      setCurve(c, "AccelerationBySpeed", s.AccelerationBySpeed, bikeAccelMult())
    end,
  },
  MBatcycleWheelieConfig = {
    copyName = "BatcycleWheelieConfig_TightControls",
    capture = function(c)
      return { MaxSpeed = c.MaxSpeed, TargetMaxSpeed = curveKeys(c, "TargetMaxSpeed"),
               AccelerationBySpeed = curveKeys(c, "AccelerationBySpeed") }
    end,
    apply = function(c, s)
      local target = rideSpeed() or s.MaxSpeed * bikeSpeedMult()
      local wf = target / s.MaxSpeed
      c.MaxSpeed = target
      setCurve(c, "TargetMaxSpeed", s.TargetMaxSpeed, wf)
      setCurve(c, "AccelerationBySpeed", s.AccelerationBySpeed, bikeAccelMult(), wf)
    end,
  },
}

rideSpeed = function()
  local s = bikeStock.MBatcycleConfig
  return s and s.MaxSpeed * bikeSpeedMult() or nil
end

local function applyBikeCopies()
  -- ride first: the wheelie target speed depends on it
  for _, cn in ipairs({ "MBatcycleConfig", "MBatcycleWheelieConfig" }) do
    local c, s = bikeCopies[cn], bikeStock[cn]
    if c ~= nil and c:IsValid() and s ~= nil then
      local ok, err = pcall(BIKE_SPECS[cn].apply, c, s)
      if not ok then log("bike apply error (" .. cn .. "): " .. tostring(err)) end
    end
  end
end

local function bikeTick()
  -- fix off: no private copies are created (already made copies are reset to stock by applyBikes)
  if TUNE.bikeFix ~= 1 then return end
  local pc = getLocalPC()
  if pc == nil then return end
  local hero = pc.Pawn
  if hero == nil or not hero:IsValid() then return end
  local okB, bike = pcall(function() return hero.BatcycleComponent.BatCycle end)
  if not okB or bike == nil or not bike:IsValid() then return end
  local list = bike.Configs.Configs
  local changed = false
  list:ForEach(function(i, e)
    local cur = e:get()
    if not cur:IsValid() then return end
    local cn = cur:GetClass():GetFName():ToString()
    local spec = BIKE_SPECS[cn]
    if spec == nil then return end
    if cur:GetFName():ToString() == spec.copyName then
      bikeCopies[cn] = cur
      return
    end
    -- cur is the shared asset: capture stock once, then give this bike its own copy
    if bikeStock[cn] == nil then bikeStock[cn] = spec.capture(cur) end
    local copy = StaticConstructObject(cur:GetClass(), bike, FName(spec.copyName), 0, 0, false, false, cur)
    if copy == nil or not copy:IsValid() then log("bike config copy failed: " .. cn) return end
    list[i] = copy
    bikeCopies[cn] = copy
    changed = true
  end)
  if changed then
    applyBikeCopies()
    local ride, wheelie = bikeCopies.MBatcycleConfig, bikeCopies.MBatcycleWheelieConfig
    log(string.format("local bike %s: private configs, ride MaxSpeed %s, wheelie MaxSpeed %s",
      bike:GetFName():ToString(), ride and string.format("%.0f", ride.MaxSpeed) or "-",
      wheelie and string.format("%.0f", wheelie.MaxSpeed) or "-"))
  end
end

LoopAsync(BIKE_POLL_MS, function()
  ExecuteInGameThread(function()
    local ok, err = pcall(bikeTick)
    if not ok then log("bike tick error: " .. tostring(err)) end
  end)
  return false
end)

local function applyBikes() applyBikeCopies() end

-- ===================== Scanning (sleeps when nothing new) =====================
local idleScans = 0
local scanning = true

local function wakeScanner(reason)
  if not scanning then log("rescan: " .. reason) end
  scanning = true
  idleScans = 0
end

local function scanAll()
  local t0 = os.clock()
  local added = scanCameraConfigs() + scanMovementConfigs() + scanTurnAnims()
  local ms = (os.clock() - t0) * 1000
  if added > 0 then
    idleScans = 0
    log(string.format("scan took %.1f ms", ms))
    return
  end
  idleScans = idleScans + 1
  if idleScans >= IDLE_SCANS_BEFORE_SLEEP then
    scanning = false
    log(string.format("scanner sleeping (last scan %.1f ms)", ms))
  end
end

LoopAsync(SCAN_INTERVAL_MS, function()
  if scanning then
    ExecuteInGameThread(function()
      local ok, err = pcall(scanAll)
      if not ok then log("scan error: " .. tostring(err)) end
    end)
  end
  return false
end)

-- new pawn / map -> new configs may have loaded
local okHook, hookErr = pcall(function()
  RegisterHook("/Script/Engine.PlayerController:ClientRestart", function() wakeScanner("ClientRestart") end)
end)
if not okHook then log("ClientRestart hook failed: " .. tostring(hookErr)) end
-- NotifyOnNewObject is avoided on purpose: it relies on UE4SS create listeners, which only work
-- here thanks to the patched FUObjectArray offsets and are untested on this engine fork.

-- ===================== Live tuning file =====================
local lastTuneText = nil

local function parseTune(text)
  local newOverrides = {}
  for line in text:gmatch("[^\r\n]+") do
    local k, v = line:match("^%s*([%w_%.]+)%s*=%s*([-%d%.eE]+)")
    if k and tonumber(v) then
      local field = k:match("^cfg%.(.+)$")
      if field then
        newOverrides[field] = tonumber(v)
      elseif TUNE[k] ~= nil then
        TUNE[k] = tonumber(v)
      else
        log("tune: unknown key " .. k)
      end
    end
  end
  cfgOverrides = newOverrides
end

local function pollTune()
  local f = io.open(TUNE_FILE, "r")
  if not f then return end
  local text = f:read("*a")
  f:close()
  if text == lastTuneText then return end
  lastTuneText = text
  parseTune(text)
  local nc, nm = applyCamera(), applyMovement()
  applyTurnAnims()
  applyBikes()
  local parts = {}
  for k, v in pairs(TUNE) do table.insert(parts, k .. "=" .. v) end
  for k, v in pairs(cfgOverrides) do table.insert(parts, "cfg." .. k .. "=" .. v) end
  table.sort(parts)
  log(string.format("tune applied (%d cams, %d move): %s", nc, nm, table.concat(parts, " ")))
end

LoopAsync(TUNE_POLL_MS, function()
  ExecuteInGameThread(function()
    local ok, err = pcall(pollTune)
    if not ok then log("tune error: " .. tostring(err)) end
  end)
  return false
end)

log("TightControls " .. VERSION .. " loaded from " .. MOD_DIR .. " (tune.txt live)")
