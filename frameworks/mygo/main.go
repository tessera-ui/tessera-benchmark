// MyGo 1.0 pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
// fine-grained reactive signals, flexbox layout, incremental paint / Scene
// emission via ui.NewTester — no OS window, no GPU, text-free).
package main

import (
	"encoding/json"
	"fmt"
	"math"
	"os"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"time"

	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

const (
	mygoVersion            = "1.0.0-beta.13"
	defaultWidth           = 1280
	defaultHeight          = 800
	frameStepSec           = 16_666_667.0 / 1_000_000_000.0
	listItems              = 6_000
	listRowPx              = 32.0
	scrollSpeedPxPerSecond = 96.0
	partialRows            = 32
	partialCols            = 16
	fullRows               = 32
	fullCols               = 40
)

type scenarioID string

const (
	scenarioScrollList    scenarioID = "scroll_list"
	scenarioPartialUpdate scenarioID = "partial_update"
	scenarioFullUpdate    scenarioID = "full_update"
	scenarioIdle          scenarioID = "idle"
)

var allScenarios = []scenarioID{
	scenarioScrollList,
	scenarioPartialUpdate,
	scenarioFullUpdate,
	scenarioIdle,
}

type runConfig struct {
	width           uint32
	height          uint32
	warmupFrames    uint32
	samples         int
	framesPerSample uint32
	scenarios       []scenarioID
}

type scenarioResult struct {
	Scenario         scenarioID `json:"scenario"`
	MeasuredFrames   uint32     `json:"measured_frames"`
	MedianUs         *float64   `json:"median_us,omitempty"`
	P95Us            *float64   `json:"p95_us,omitempty"`
	MinUs            *float64   `json:"min_us,omitempty"`
	MaxUs            *float64   `json:"max_us,omitempty"`
	AllocsPerFrame   *float64   `json:"allocs_per_frame,omitempty"`
	AllocKiBPerFrame *float64   `json:"alloc_kib_per_frame,omitempty"`
	LiveHeapKiB      float64    `json:"live_heap_kib"`
}

type frameworkReport struct {
	Framework       string           `json:"framework"`
	Version         string           `json:"version"`
	StageScope      string           `json:"stage_scope"`
	TextShaping     string           `json:"text_shaping"`
	OS              string           `json:"os"`
	Arch            string           `json:"arch"`
	Viewport        [2]uint32        `json:"viewport"`
	WarmupFrames    uint32           `json:"warmup_frames"`
	Samples         int              `json:"samples"`
	FramesPerSample uint32           `json:"frames_per_sample"`
	Results         []scenarioResult `json:"results"`
}

// Deterministic workload helpers matching crates/bench-common/src/lib.rs.

func partialCardValue(row, col, activeRow int, tick uint64) uint64 {
	rowVal := uint64(row)
	if row == activeRow {
		rowVal = tick
	}
	return rowVal*31 + uint64(col)
}

func partialBarWidth(val uint64) float32 {
	return float32(12 + val%53)
}

func partialBarColor(val uint64) s.Color {
	r := uint8(75 + (val*41)%140)
	g := uint8(95 + (val*67)%125)
	b := uint8(120 + (val*101)%115)
	return s.RGB(r, g, b)
}

func fullBoxValue(row, col int, tick uint64) uint64 {
	return tick*31 + uint64(row)*17 + uint64(col)
}

func fullBoxWidth(row, col int, tick uint64) float32 {
	return float32(20 + fullBoxValue(row, col, tick)%8)
}

func fullBoxColor(row, col int, tick uint64) s.Color {
	v := fullBoxValue(row, col, tick)
	r := uint8(80 + (v*37)%140)
	g := uint8(90 + (v*73)%130)
	b := uint8(110 + (v*113)%120)
	return s.RGB(r, g, b)
}

func listRowBadgeColor(index int) s.Color {
	v := uint64(index) * 1_140_071_481_932_319_8485
	r := uint8(90 + (v>>12)%130)
	g := uint8(100 + (v>>20)%120)
	b := uint8(125 + (v>>28)%110)
	return s.RGB(r, g, b)
}

func listRowBarWidth(index int) float32 {
	return float32(80 + (index*37)%400)
}

func listRowColor(index int) s.Color {
	v := uint64(index) * 2_654_435_761
	r := uint8(70 + (v>>8)%140)
	g := uint8(85 + (v>>16)%130)
	b := uint8(105 + (v>>24)%120)
	return s.RGB(r, g, b)
}

func listRowSubBarWidth(index int) float32 {
	return float32(40 + (index*53)%160)
}

func listRowSubColor(index int) s.Color {
	v := uint64(index) * 2_246_822_519
	r := uint8(135 + (v>>8)%80)
	g := uint8(145 + (v>>16)%75)
	b := uint8(160 + (v>>24)%70)
	return s.RGB(r, g, b)
}

func parseScenario(raw string) (scenarioID, error) {
	switch strings.ReplaceAll(strings.ToLower(raw), "-", "_") {
	case "scroll_list":
		return scenarioScrollList, nil
	case "partial_update":
		return scenarioPartialUpdate, nil
	case "full_update":
		return scenarioFullUpdate, nil
	case "idle":
		return scenarioIdle, nil
	default:
		return "", fmt.Errorf("unknown scenario %q", raw)
	}
}

func parseArgs(args []string) (runConfig, error) {
	cfg := runConfig{
		width:           defaultWidth,
		height:          defaultHeight,
		warmupFrames:    60,
		samples:         15,
		framesPerSample: 60,
	}
	for i := 0; i < len(args); i++ {
		arg := args[i]
		var flagName, flagVal string
		hasEq := false
		if eq := strings.IndexByte(arg, '='); eq >= 0 {
			flagName = arg[:eq]
			flagVal = arg[eq+1:]
			hasEq = true
		} else {
			flagName = arg
		}
		nextVal := func() (string, error) {
			if hasEq {
				return flagVal, nil
			}
			if i+1 >= len(args) {
				return "", fmt.Errorf("missing value for %s", flagName)
			}
			i++
			return args[i], nil
		}
		switch flagName {
		case "--scenario":
			v, err := nextVal()
			if err != nil {
				return cfg, err
			}
			sc, err := parseScenario(v)
			if err != nil {
				return cfg, err
			}
			cfg.scenarios = append(cfg.scenarios, sc)
		case "--warmup-frames":
			v, err := nextVal()
			if err != nil {
				return cfg, err
			}
			n, err := strconv.ParseUint(v, 10, 32)
			if err != nil {
				return cfg, err
			}
			cfg.warmupFrames = uint32(n)
		case "--samples":
			v, err := nextVal()
			if err != nil {
				return cfg, err
			}
			n, err := strconv.Atoi(v)
			if err != nil {
				return cfg, err
			}
			if n < 1 {
				n = 1
			}
			cfg.samples = n
		case "--frames-per-sample":
			v, err := nextVal()
			if err != nil {
				return cfg, err
			}
			n, err := strconv.ParseUint(v, 10, 32)
			if err != nil {
				return cfg, err
			}
			if n < 1 {
				n = 1
			}
			cfg.framesPerSample = uint32(n)
		case "--width":
			v, err := nextVal()
			if err != nil {
				return cfg, err
			}
			n, err := strconv.ParseUint(v, 10, 32)
			if err != nil {
				return cfg, err
			}
			cfg.width = uint32(n)
		case "--height":
			v, err := nextVal()
			if err != nil {
				return cfg, err
			}
			n, err := strconv.ParseUint(v, 10, 32)
			if err != nil {
				return cfg, err
			}
			cfg.height = uint32(n)
		default:
			return cfg, fmt.Errorf("unknown flag %q", flagName)
		}
	}
	if len(cfg.scenarios) == 0 {
		cfg.scenarios = append([]scenarioID(nil), allScenarios...)
	}
	return cfg, nil
}

func rustOS() string {
	if runtime.GOOS == "darwin" {
		return "macos"
	}
	return runtime.GOOS
}

func rustArch() string {
	switch runtime.GOARCH {
	case "amd64":
		return "x86_64"
	case "arm64":
		return "aarch64"
	default:
		return runtime.GOARCH
	}
}

func percentile(sorted []float64, q float64) float64 {
	if len(sorted) == 0 {
		return 0
	}
	idx := int(math.Round(float64(len(sorted)-1) * q))
	if idx < 0 {
		idx = 0
	}
	if idx >= len(sorted) {
		idx = len(sorted) - 1
	}
	return sorted[idx]
}

func ptr(v float64) *float64 { return &v }

func measureScenario(sc scenarioID, cfg runConfig, stepBatch func(uint32)) scenarioResult {
	// Initial mount frame + warmup frames.
	stepBatch(1)
	if cfg.warmupFrames > 0 {
		stepBatch(cfg.warmupFrames)
	}

	if sc == scenarioIdle {
		runtime.GC()
		var ms runtime.MemStats
		runtime.ReadMemStats(&ms)
		return scenarioResult{
			Scenario:       sc,
			MeasuredFrames: 0,
			LiveHeapKiB:    float64(ms.HeapAlloc) / 1024.0,
		}
	}

	sampleUs := make([]float64, 0, cfg.samples)
	var totalAllocs uint64
	var totalAllocBytes uint64
	var before, after runtime.MemStats

	for range cfg.samples {
		runtime.ReadMemStats(&before)
		start := time.Now()
		stepBatch(cfg.framesPerSample)
		elapsed := time.Since(start)
		runtime.ReadMemStats(&after)

		if after.Mallocs >= before.Mallocs {
			totalAllocs += after.Mallocs - before.Mallocs
		}
		if after.TotalAlloc >= before.TotalAlloc {
			totalAllocBytes += after.TotalAlloc - before.TotalAlloc
		}

		usPerFrame := float64(elapsed.Nanoseconds()) / 1000.0 / float64(cfg.framesPerSample)
		sampleUs = append(sampleUs, usPerFrame)
	}

	runtime.GC()
	var endMem runtime.MemStats
	runtime.ReadMemStats(&endMem)

	slices.Sort(sampleUs)
	measuredFrames := uint32(cfg.samples) * cfg.framesPerSample
	measuredFramesF := float64(measuredFrames)

	return scenarioResult{
		Scenario:         sc,
		MeasuredFrames:   measuredFrames,
		MedianUs:         ptr(percentile(sampleUs, 0.50)),
		P95Us:            ptr(percentile(sampleUs, 0.95)),
		MinUs:            ptr(sampleUs[0]),
		MaxUs:            ptr(sampleUs[len(sampleUs)-1]),
		AllocsPerFrame:   ptr(float64(totalAllocs) / measuredFramesF),
		AllocKiBPerFrame: ptr(float64(totalAllocBytes) / 1024.0 / measuredFramesF),
		LiveHeapKiB:      float64(endMem.HeapAlloc) / 1024.0,
	}
}

// Static styles shared across scenes.
var (
	styleWhiteFill = s.Of(s.Width(s.Fill), s.Height(s.Fill), s.Background(s.RGB(255, 255, 255)))
	styleRootPad8  = s.Of(s.Width(s.Fill), s.Height(s.Fill), s.Background(s.RGB(255, 255, 255)), s.Padding(8))
	styleListBare  = s.Of(s.Width(s.Fill), s.Height(s.Fill), s.Padding(0), s.Background(s.RGB(255, 255, 255)))
	styleListRows  = s.Padding(0)
	styleScrollRow = s.Of(s.Width(1200), s.Height(listRowPx), s.Padding(6), s.Align(s.Center))
	styleBadgeBase = s.Of(s.Width(14), s.Height(14), s.Margin(2))
	styleBarBase   = s.Of(s.Height(12), s.Margin(2))
	styleSubBase   = s.Of(s.Height(10), s.Margin(2))
	styleGridRow   = s.Of(s.Width(s.Fill), s.Height(24))
	styleCardOuter = s.Of(s.Width(78), s.Height(24), s.Padding(2))
	styleCardInner = s.Of(s.Width(s.Fill), s.Height(s.Fill), s.Background(s.RGB(245, 245, 248)), s.Radius(4), s.Padding(3))
	styleCardLabel = s.Of(s.Width(36), s.Height(4), s.Background(s.RGB(200, 204, 212)))
	styleCardBar   = s.Of(s.Height(6), s.Margin(1))
	styleFullBox   = s.Of(s.Height(20), s.Margin(2))
)

type rowState struct {
	active bool
	tick   uint64
}

func runOne(sc scenarioID, cfg runConfig) scenarioResult {
	w, h := float32(cfg.width), float32(cfg.height)

	switch sc {
	case scenarioScrollList:
		items := make([]int, listItems)
		for i := range items {
			items[i] = i
		}
		var listEl *ui.ListElement[int, int]
		tester := ui.NewTester(func() {
			listEl = ui.List(items, func(i int) int { return i }, func(index int, _ ui.ListRow) {
				ui.Row().Style(styleScrollRow).Children(func() {
					ui.Box().Style(s.Of(styleBadgeBase, s.Background(listRowBadgeColor(index))))
					ui.Box().Style(s.Of(styleBarBase, s.Width(s.Length(listRowBarWidth(index))), s.Background(listRowColor(index))))
					ui.Box().Style(s.Of(styleSubBase, s.Width(s.Length(listRowSubBarWidth(index))), s.Background(listRowSubColor(index))))
				})
			}).RowHeight(listRowPx).RowStyle(styleListRows).Style(styleListBare)
		}, w, h)

		scrollRange := math.Max(float64(listItems)*listRowPx-float64(cfg.height), 1.0)
		var frameIndex uint64
		prevOffset := 0.0

		res := measureScenario(sc, cfg, func(frames uint32) {
			for range frames {
				elapsed := float64(frameIndex) * frameStepSec
				offset := math.Mod(elapsed*scrollSpeedPxPerSecond, scrollRange)
				dy := offset - prevOffset
				if dy < 0 {
					listEl.ScrollTo(0, s.Start)
					if offset > 0 {
						listEl.ScrollBy(float32(offset))
					}
				} else if dy > 0 {
					listEl.ScrollBy(float32(dy))
				}
				prevOffset = offset
				tester.Frame()
				frameIndex++
			}
		})
		runtime.KeepAlive(tester)
		return res

	case scenarioPartialUpdate:
		var rowSignals [partialRows]*ui.Signal[rowState]
		for r := range partialRows {
			rowSignals[r] = ui.NewSignal(rowState{active: r == 0, tick: 0})
		}

		tester := ui.NewTester(func() {
			ui.Column().Style(styleRootPad8).Children(func() {
				for r := range partialRows {
					rowIdx := r
					rowSig := rowSignals[r]
					ui.Row().Style(styleGridRow).Children(func() {
						for c := range partialCols {
							colIdx := c
							ui.Box().Style(styleCardOuter).Children(func() {
								ui.Column().Style(styleCardInner).Children(func() {
									ui.Box().Style(styleCardLabel)
									ui.Box().Style(s.Dynamic(func() s.Attr {
										st := rowSig.Get()
										activeRow := (rowIdx + 1) % partialRows
										tick := uint64(0)
										if st.active {
											activeRow = rowIdx
											tick = st.tick
										}
										val := partialCardValue(rowIdx, colIdx, activeRow, tick)
										return s.Of(
											styleCardBar,
											s.Width(s.Length(partialBarWidth(val))),
											s.Background(partialBarColor(val)),
										)
									}))
								})
							})
						}
					})
				}
			})
		}, w, h)

		var frameIndex uint64
		res := measureScenario(sc, cfg, func(frames uint32) {
			for range frames {
				prevRow := int(frameIndex % partialRows)
				nextTick := frameIndex + 1
				nextRow := int(nextTick % partialRows)
				rowSignals[prevRow].Set(rowState{active: false, tick: 0})
				rowSignals[nextRow].Set(rowState{active: true, tick: nextTick})
				tester.Frame()
				frameIndex = nextTick
			}
		})
		runtime.KeepAlive(tester)
		return res

	case scenarioFullUpdate:
		tickSig := ui.NewSignal(uint64(0))
		tester := ui.NewTester(func() {
			ui.Column().Style(styleRootPad8).Children(func() {
				for r := range fullRows {
					rowIdx := r
					ui.Row().Style(styleGridRow).Children(func() {
						for c := range fullCols {
							colIdx := c
							ui.Box().Style(s.Dynamic(func() s.Attr {
								t := tickSig.Get()
								return s.Of(
									styleFullBox,
									s.Width(s.Length(fullBoxWidth(rowIdx, colIdx, t))),
									s.Background(fullBoxColor(rowIdx, colIdx, t)),
								)
							}))
						}
					})
				}
			})
		}, w, h)

		var frameIndex uint64
		res := measureScenario(sc, cfg, func(frames uint32) {
			for range frames {
				frameIndex++
				tickSig.Set(frameIndex)
				tester.Frame()
			}
		})
		runtime.KeepAlive(tester)
		return res

	case scenarioIdle:
		tester := ui.NewTester(func() {
			ui.Box().Style(styleWhiteFill)
		}, w, h)
		res := measureScenario(sc, cfg, func(frames uint32) {
			for range frames {
				tester.Frame()
			}
		})
		runtime.KeepAlive(tester)
		return res

	default:
		panic(fmt.Sprintf("unsupported scenario %q", sc))
	}
}

func main() {
	cfg, err := parseArgs(os.Args[1:])
	if err != nil {
		fmt.Fprintf(os.Stderr, "bench-mygo: %v\n", err)
		os.Exit(2)
	}

	results := make([]scenarioResult, 0, len(cfg.scenarios))
	for _, sc := range cfg.scenarios {
		results = append(results, runOne(sc, cfg))
	}

	report := frameworkReport{
		Framework:       "mygo",
		Version:         mygoVersion,
		StageScope:      "signals + flexbox layout + incremental paint/Scene via ui.NewTester (no GPU, text-free)",
		TextShaping:     "none (text-free UI workload)",
		OS:              rustOS(),
		Arch:            rustArch(),
		Viewport:        [2]uint32{cfg.width, cfg.height},
		WarmupFrames:    cfg.warmupFrames,
		Samples:         cfg.samples,
		FramesPerSample: cfg.framesPerSample,
		Results:         results,
	}

	enc, err := json.Marshal(report)
	if err != nil {
		fmt.Fprintf(os.Stderr, "bench-mygo: marshal report: %v\n", err)
		os.Exit(1)
	}
	fmt.Println(string(enc))
}
