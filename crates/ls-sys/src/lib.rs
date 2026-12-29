//! The library's C++ kernels of land change simulation, for Terraflux.
//!
//! [`ffi`] is the cxx bridge to the shim (`shim/shim.cc`) over the library's
//! `simcore`, `lsmcore`, `nlmcore` and `gtbcore` libraries; the functions of this crate
//! wrap it with Rust types. Maps are row-major `f64` cells with NaN for
//! missing ones; matrices of cells x classes are row-major (cell `i`, class
//! `j` at `i * ncode + j`).
//!
//! The kernels are the same code that the library's Python package runs, so
//! a model run here gives the same bits as `tf.simulate` with the same seed.

#[allow(clippy::too_many_arguments)] // the kernels take their settings one by one
#[cxx::bridge(namespace = "tfx")]
pub mod ffi {
    struct CluesOut {
        allocation: Vec<f64>,
        iterations: i32,
        converged: bool,
        max_diff: f64,
        mean_diff: f64,
    }

    struct OrderedOut {
        allocation: Vec<f64>,
        iterations: i32,
        converged: bool,
        short_cells: i64,
    }

    struct NbRule {
        cls: f64,
        threshold: f64,
        wy: i32,
        wx: i32,
        weights: Vec<f64>,
    }

    #[derive(Debug, Clone, PartialEq)]
    struct GlmFit {
        coefficients: Vec<f64>,
        pivot: Vec<i32>,
        rank: i32,
        iterations: i32,
        converged: bool,
        boundary: bool,
        deviance: f64,
        null_deviance: f64,
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    struct WoeWeights {
        plus: f64,
        contrast: f64,
        significant: bool,
    }

    struct PatchSpec {
        from: i32,
        to: i32,
        probability: Vec<f64>,
        expand: i64,
        patch: i64,
        e_mean: f64,
        e_var: f64,
        e_iso: f64,
        p_mean: f64,
        p_var: f64,
        p_iso: f64,
    }

    struct PatchOut {
        landscape: Vec<i32>,
        expanded: Vec<i64>,
        patched: Vec<i64>,
        patches: Vec<i64>,
    }

    struct SimilarityOut {
        first: Vec<f32>,
        second: Vec<f32>,
        first_mean: f64,
        second_mean: f64,
    }

    struct CarsOut {
        landscape: Vec<i32>,
        iterations: i64,
        converged: bool,
        decays: i64,
        /// the cells of each region x class after the last iteration
        last: Vec<i64>,
    }

    /// GuidosToolbox's FAD at one window: the density (0-100 on the foreground, GTB's codes 101 background, 102
    /// missing, 105 and 106 special backgrounds elsewhere), the same density everywhere, the classes 1 (rare) to
    /// 6 (intact), the foreground's cells and those of each class, the density summed over the foreground.
    /// One scenario of a habitat graph (the library's conn_analyse): the link analysis (Conefor's NC, NL, H,
    /// IIC...) and/or the probabilistic one (F, AWF, PC); per node with `importance`, per edge with `edges`, the
    /// betweenness with `betweenness` (empty what was not asked for).
    struct ConnAnalysis {
        nl: i64,
        nc: i32,
        h: f64,
        iic_reach: f64,
        iic_direct: f64,
        unreach_aa: f64,
        comp_sq: f64,
        component: Vec<i32>,
        iic_row: Vec<f64>,
        unreach_a: Vec<f64>,
        h_row: Vec<f64>,
        iic_conn: Vec<f64>,
        h_conn: Vec<f64>,
        degree: Vec<i64>,
        pieces: Vec<i32>,
        pieces_sq: Vec<f64>,
        bc: Vec<f64>,
        bc_iic: Vec<f64>,
        link_i: Vec<i32>,
        link_j: Vec<i32>,
        edge_iic: Vec<f64>,
        edge_h: Vec<f64>,
        pc_num: f64,
        pc_direct: f64,
        f_row: Vec<f64>,
        awf_row: Vec<f64>,
        pc_row: Vec<f64>,
        pc_conn: Vec<f64>,
        bc_pc: Vec<f64>,
        edge_i: Vec<i32>,
        edge_j: Vec<i32>,
        edge_pc: Vec<f64>,
    }

    /// The nodes of a raster of patch ids: the ids (increasing), their cells, their centroids (when asked) and
    /// every cell's node (-1 none).
    struct ConnRasterNodes {
        ids: Vec<i32>,
        cells: Vec<i64>,
        cx: Vec<f64>,
        cy: Vec<f64>,
        node: Vec<i32>,
    }

    /// Pairs of nodes i < j (sorted) and their distance.
    struct ConnPairs {
        i: Vec<i32>,
        j: Vec<i32>,
        distance: Vec<f64>,
    }

    /// samc's transient part Q: the raster cell of every state and the steps between states.
    struct ConnSamc {
        cell: Vec<i64>,
        from: Vec<i32>,
        to: Vec<i32>,
        q: Vec<f64>,
    }

    /// gdistance's conductance graph: neighbouring cells a < b and their conductance.
    struct ConnConductance {
        a: Vec<i64>,
        b: Vec<i64>,
        conductance: Vec<f64>,
    }

    /// The gains of the connectivity numerator and of H when a node or an edge is added.
    struct ConnGains {
        num: Vec<f64>,
        h: Vec<f64>,
    }

    /// igraph's betweenness, the sums of the shortest path lengths and the nodes reached from each node.
    struct ConnCentrality {
        betweenness: Vec<f64>,
        closeness_sum: Vec<f64>,
        reached: Vec<i32>,
    }

    /// A fitted maxnet (the library's port of the maxnet package): every column of the model matrix (its kind 0
    /// linear, 1 quadratic, 2 hinge, 3 threshold, 4 categorical, 5 product; variables, knots and the knots' names
    /// as R writes them), the regularisation, glmnet's path, the nonzero coefficients, alpha and entropy.
    struct MaxnetFit {
        classes: String,
        kind: Vec<i32>,
        var: Vec<i32>,
        var2: Vec<i32>,
        k1: Vec<f64>,
        k2: Vec<f64>,
        pk1: Vec<f64>,
        pk2: Vec<f64>,
        s1: Vec<String>,
        s2: Vec<String>,
        penalty: Vec<f64>,
        lambda: Vec<f64>,
        feature_min: Vec<f64>,
        feature_max: Vec<f64>,
        var_min: Vec<f64>,
        var_max: Vec<f64>,
        sample_means: Vec<f64>,
        majority: Vec<i32>,
        beta_index: Vec<i32>,
        betas: Vec<f64>,
        alpha: f64,
        entropy: f64,
        n_passes: i64,
        n_added: i64,
        n_rows: i64,
    }

    /// spThin's thin.algorithm: every repetition's records kept (reps x n, 1 kept) and how many.
    struct ThinOut {
        keep: Vec<u8>,
        kept: Vec<i64>,
    }

    /// Circles around points as CoordinateCleaner draws them: per point its parts (rings), per ring its
    /// vertices, and the coordinates (x, y interleaved) one ring after the other.
    /// A piece of exactextract's coverage of a feature (lsio::exact_sums' loop): the window of the grid (its first
    /// row and column, rows and columns), the coverage's rows and columns, its offset in the window, the covered
    /// fraction of every cell (rows x cols); `empty` when the piece covers nothing.
    struct ExactPiece {
        empty: bool,
        i0: i64,
        j0: i64,
        wrows: i64,
        wcols: i64,
        rows: i64,
        cols: i64,
        x_off: i64,
        y_off: i64,
        fraction: Vec<f32>,
    }

    struct CirclesOut {
        parts: Vec<i64>,
        vertices: Vec<i64>,
        xy: Vec<f64>,
    }

    /// NLMR's nlm_mosaicfield before rescaling: the sum (empty without steps), each step's sum one after the
    /// other (`collect`), the infinite field (`infinit`, else empty).
    struct NlmMosaicOut {
        sum: Vec<f64>,
        steps: Vec<f64>,
        n_steps: i64,
        infinit: Vec<f64>,
    }

    /// Germs of a Voronoi mosaic and their values, in the order drawn.
    struct NlmGermsOut {
        x: Vec<f64>,
        y: Vec<f64>,
        v: Vec<f64>,
    }

    struct FadOut {
        density: Vec<u8>,
        raw: Vec<u8>,
        classes: Vec<u8>,
        foreground: i64,
        class_counts: Vec<i64>,
        density_sum: i64,
    }

    /// FAD at several windows: the density at each, one map after the other, their average and its classes;
    /// rows of the window (0 for the average), the shares of intact, interior, dominant, transitional, patchy
    /// and rare foreground, and the average density.
    struct FadScalesOut {
        maps: Vec<u8>,
        multiscale: Vec<u8>,
        classes: Vec<u8>,
        stats: Vec<f64>,
    }

    /// SPA's classes and the objects of the foreground, cores, margins, core-openings, edges, perforations, islets
    /// and contiguous foreground (-1 where the variant has none).
    struct SpaOut {
        map: Vec<u8>,
        counts: Vec<i64>,
    }

    /// GTB's Accounting: the thresholds used, the size classes in GTB's colour codes, the objects' ids and each
    /// cell's object's area (0 background, -1 missing, -3 and -4 special backgrounds), the area of each object.
    struct AccountingOut {
        thresholds: Vec<i64>,
        classes: Vec<u8>,
        ids: Vec<i32>,
        area: Vec<i32>,
        object_area: Vec<i64>,
        /// the ids of the largest, second and third largest objects (ties share a rank): per rank its count, then
        /// its ids
        largest: Vec<i64>,
    }

    /// GTB's spatial joint entropy of a map: the index (% of the most) and the counts of each pair of neighbours.
    struct EntropyOut {
        index: f64,
        histogram: Vec<u64>,
    }

    /// The cells of each class of a landscape mosaic of 103 classes, and their % of the cells with data.
    struct MosaicStatsOut {
        codes: Vec<i32>,
        counts: Vec<u64>,
        percentages: Vec<f64>,
    }

    /// Parcellation: rows of the class, its parcels, cells, APS, AWAPS, AWAPS over the data, division and PARC;
    /// the whole map's parcels, cells with data, APS, AWAPS, division and PARC; each cell's parcel.
    struct ParcellationOut {
        classes: Vec<f64>,
        global: Vec<f64>,
        labels: Vec<u32>,
    }

    /// A change between two maps: its map in GTB's codes, the counts and values of its report (in the order the
    /// function says), and a matrix of classes where it has one.
    struct ChangeOut {
        map: Vec<u8>,
        counts: Vec<i64>,
        values: Vec<f64>,
        matrix: Vec<i64>,
    }

    /// GTB's Euclidean distance: signed (positive in the foreground), GTB's byte map, and the foreground's cells,
    /// mean and largest distance, then the background's.
    struct DistanceOut {
        distance: Vec<f32>,
        bytes: Vec<u8>,
        stats: Vec<f64>,
    }

    /// GTB's Influence Zones or Proximity: the classes (GTB's viewport codes), the object ids, the zones, the
    /// proximity distance and connected area gain (proximity), the objects' areas (index 0 the rest), their count;
    /// the watershed lines (proximity) as x, y, nbr, clength, cag, k, then k ids and k areas; the least proximity
    /// and its cells (-1 without lines).
    struct InfluenceOut {
        classes: Vec<u8>,
        ids: Vec<i32>,
        zones: Vec<i32>,
        distance: Vec<i32>,
        cag: Vec<i64>,
        object_area: Vec<i64>,
        n_objects: i32,
        lines: Vec<i64>,
        prox_min: i64,
        prox_min_count: i64,
    }

    /// GTB's least-cost path between two markers: the cost from A plus from B, the path (1), its length, its cells
    /// in the background, their resistance and mean distance (with a distance map).
    struct LcpOut {
        cost: Vec<f32>,
        path: Vec<u8>,
        path_length: i64,
        rest_pixels: i64,
        expense: f64,
        avg_distance: f64,
    }

    /// The secant bound of the total intactness: u0 + sum_i sigma_i t_i.
    struct SecantOut {
        u0: f64,
        sigma: Vec<f64>,
    }

    /// The options of the landscape metrics, as the library's (and landscapemetrics'): NaN for a distance or a
    /// number not given; contrast and similarity weights as (class a, class b, weight) one after the other.
    #[derive(Debug, Clone, PartialEq)]
    struct LsmOptions {
        directions: i32,
        count_boundary: bool,
        consider_boundary: bool,
        edge_depth: i32,
        cell_center: bool,
        classes_max: f64,
        neighbourhood: i32,
        ordered: bool,
        base: String,
        fragstats: bool,
        search_radius: f64,
        connect_threshold: f64,
        boundary_contrast: f64,
        contrast: Vec<f64>,
        similarity: Vec<f64>,
    }

    /// Landscape metrics as landscapemetrics' calculate_lsm: a row per value, by metric (in the order asked),
    /// class and patch; the class and the patch flagged when the row has none. The map's classes; with the
    /// labels asked, each cell's patch (1.., 0 none) and each patch's class (an index into the classes).
    struct LsmTable {
        class_values: Vec<i32>,
        metric: Vec<i16>,
        cls: Vec<i32>,
        cls_na: Vec<u8>,
        id: Vec<i32>,
        id_na: Vec<u8>,
        value: Vec<f64>,
        labels: Vec<i32>,
        patch_class: Vec<i32>,
    }

    /// plangea's original vegetation of the pixels with land: the share of every natural class originally and
    /// that restored land returns to (k x n), where it came from (0 past cover, 1 the ecoregion's, 2 the
    /// failsafe), and the failsafe shares (k).
    struct VegetationOut {
        original: Vec<f64>,
        restore: Vec<f64>,
        source: Vec<u8>,
        fill: Vec<f64>,
    }

    /// The current and potential area of habitat of every species.
    struct HabitatOut {
        now: Vec<f64>,
        potential: Vec<f64>,
    }

    /// The habitat each species gains per unit of a pixel restored: CSR rows by species.
    struct GainOut {
        indptr: Vec<i64>,
        index: Vec<i64>,
        gain: Vec<f64>,
    }

    /// Zonation's statistics of the layers: the cells seen, and per layer its zeros, negative values, cells
    /// without data, its largest value (after the thresholds) and its largest one before them.
    struct PrioStatsOut {
        pixels: i64,
        zeros: Vec<i64>,
        negative: Vec<i64>,
        nodata: Vec<i64>,
        max_values: Vec<f32>,
        orig_max_values: Vec<f32>,
    }

    /// Zonation's settings of a ranking: the rule (ABF, CAZ1, CAZ2, CAZMAX, CAZP, CAZPW, RAND, LOAD) and its
    /// parameter, per layer the weight and ABF's z (NaN: the parameter), and the iterations' settings.
    struct PrioSettings {
        rule: String,
        param: f64,
        weights: Vec<f32>,
        abf_z: Vec<f32>,
        cost_in_ranking: bool,
        max_iterations: i32,
        ranking_error: f32,
        stop_on_plateau: bool,
        smoothing: f32,
        curves_interval: f32,
        seed: u64,
    }

    /// Zonation's ranking: the cells with data (their index in the map), the rank of each and the order they
    /// were removed in, the iterations and the ranking error (a fraction) of each; the curves (the rank at each
    /// sample, the remaining level of every layer (samples x layers), the cost), the AUC and total cost; per
    /// layer its sum and the quantization's error (%).
    struct PrioRankOut {
        cell_index: Vec<i64>,
        rank: Vec<f32>,
        order: Vec<u32>,
        iterations: i32,
        ranking_error: f64,
        history_error: Vec<f64>,
        curve_rank: Vec<f32>,
        curve_levels: Vec<f32>,
        curve_cost: Vec<f64>,
        auc: f64,
        total_cost: f64,
        curve_interval: i64,
        orig_abs_sums: Vec<f64>,
        quantization_errors: Vec<f64>,
    }

    /// Zonation's data: its bits; per layer the sums of the normalized and of the input values, the scale of the
    /// quantized values, the initial levels and the quantization errors (%).
    struct PrioDataInfo {
        bits: i32,
        max_norm_sums: Vec<f64>,
        orig_abs_sums: Vec<f64>,
        layer_scale: Vec<f64>,
        initial_levels: Vec<f64>,
        quantization_errors: Vec<f64>,
    }

    /// Omniscape's cumulative current (and flow potential when asked), the targets solved and the threads used.
    struct OmniscapeOut {
        current: Vec<f64>,
        flow_potential: Vec<f64>,
        n_targets: i64,
        threads: i32,
    }

    /// Circuitscape's pairwise mode on a raster: the resistances (n x n) and the cumulative and largest currents
    /// (empty unless asked for).
    struct PairwiseOut {
        resistances: Vec<f64>,
        cum: Vec<f64>,
        max: Vec<f64>,
        /// Per pair solved with map options: its focal indices, its voltage and current grids (nx x ny each,
        /// one after the other; empty when not asked).
        pair_ci: Vec<i32>,
        pair_cj: Vec<i32>,
        pair_volt: Vec<f64>,
        pair_cur: Vec<f64>,
    }

    /// Circuitscape's advanced mode on a raster: each cell's node (-1 none), the voltages and currents by node,
    /// whether it was solved.
    struct CsAdvancedOut {
        nodemap: Vec<i32>,
        voltage: Vec<f64>,
        current: Vec<f64>,
        solved: bool,
    }

    /// Circuitscape's network modes: node voltages and currents, branch currents (node r < c, value; 0-based),
    /// the components; pairwise: the resistances (n x n), the summed node and branch currents, and per pair its
    /// focal indices, the component's nodes (offsets), their voltages (when asked) and currents and its branch
    /// currents (offsets).
    struct NetworkOut {
        voltage: Vec<f64>,
        current: Vec<f64>,
        branch_r: Vec<i32>,
        branch_c: Vec<i32>,
        branch_v: Vec<f64>,
        solved: bool,
        n_components: i32,
        resistances: Vec<f64>,
        cum: Vec<f64>,
        cum_r: Vec<i32>,
        cum_c: Vec<i32>,
        cum_v: Vec<f64>,
        pair_ci: Vec<i32>,
        pair_cj: Vec<i32>,
        pair_node_off: Vec<i64>,
        pair_nodes: Vec<i32>,
        pair_voltage: Vec<f64>,
        pair_current: Vec<f64>,
        pair_branch_off: Vec<i64>,
        pair_branch_r: Vec<i32>,
        pair_branch_c: Vec<i32>,
        pair_branch_v: Vec<f64>,
    }

    /// Advanced-mode solves of many problems on one raster graph: the cells' nodes, and per problem (offsets
    /// into the concatenated lists) its voltages and currents by node, whether it was solved, its active nodes.
    struct MultiOut {
        nodemap: Vec<i32>,
        voltage: Vec<f64>,
        current: Vec<f64>,
        node_offsets: Vec<i64>,
        solved: Vec<u8>,
        active: Vec<i32>,
        active_offsets: Vec<i64>,
    }

    /// A surface fitted (a polynomial trend): its values, and spatial's failure code or the order chosen.
    struct PlaneOut {
        values: Vec<f64>,
        code: i32,
    }

    /// The bearing area curve of a surface: its bearings and heights, and the heights at the bearings asked.
    struct BearingOut {
        bearing: Vec<f64>,
        height: Vec<f64>,
        heights: Vec<f64>,
    }

    /// geodiv's areal autocorrelation image: its values (ny x nx) and extent [xmin, xmax, ymin, ymax].
    struct AacfOut {
        values: Vec<f64>,
        nx: i32,
        ny: i32,
        extent: Vec<f64>,
    }

    /// Effective resistances between cells of a symmetric transition (k x k), its volume, the volume of each
    /// connected part and each cell's part (-1 off the graph).
    struct CommuteOut {
        resistance: Vec<f64>,
        volume: f64,
        part_volume: Vec<f64>,
        part: Vec<i32>,
    }

    /// The connections of the graph of cells with outgoing connections, in flow order: from, to, value.
    struct EdgesOut {
        from: Vec<i64>,
        to: Vec<i64>,
        value: Vec<f64>,
    }

    /// Biodiverse's groups for the spatial conditions: coordinates (n x ndim, text axes their rank), which axes
    /// are numeric, the string id of each text value and group name, the cell sizes and the string table.
    struct BioGroups {
        n: i64,
        ndim: i32,
        coords: Vec<f64>,
        numeric: Vec<u8>,
        axis_str: Vec<i32>,
        name_str: Vec<i32>,
        cell_sizes: Vec<f64>,
        strings: Vec<String>,
    }

    /// A call of a compiled spatial condition (the library's bio::Call).
    #[derive(Clone)]
    struct BioCall {
        kind: i32,
        p: Vec<f64>,
        axes: Vec<i32>,
        sizes: Vec<f64>,
        origin: Vec<f64>,
        which: i32,
        index: i32,
        text: i32,
        axis: i32,
    }

    /// A spatial condition compiled for the C++ evaluator (the library's bio::Program): nodes (op, a, b, c, v),
    /// masks and rotations of n_groups values each, one after the other, and sets (CSR over the groups) with
    /// their offsets.
    struct BioProgram {
        ops: Vec<i32>,
        abc: Vec<i32>,
        v: Vec<f64>,
        seq: Vec<i32>,
        root: i32,
        n_locals: i32,
        calls: Vec<BioCall>,
        masks: Vec<u8>,
        n_masks: i32,
        set_indptr: Vec<i64>,
        set_indptr_off: Vec<i64>,
        set_indices: Vec<i32>,
        set_indices_off: Vec<i64>,
        rotations: Vec<f64>,
        n_rotations: i32,
        use_euc: bool,
        use_cell: bool,
        cell_lists: bool,
        iter_axes: Vec<i32>,
        bounds: Vec<f64>,
        self_only: bool,
        always_true: bool,
        always_false: bool,
    }

    /// Neighbour lists: a row per processing group, group indices ascending.
    struct BioCsr {
        indptr: Vec<i64>,
        indices: Vec<i32>,
    }

    /// A calculation of the index engine: its scalar and list indices, the neighbour sets it needs.
    struct BioCalcInfo {
        name: String,
        scalars: Vec<String>,
        list_names: Vec<String>,
        list_kinds: Vec<i32>,
        uses_nbr_lists: i32,
        uses_processing_element: bool,
        uses_tree: bool,
    }

    /// A basedata as the index engine reads it (the library's bio::BaseDataView, without properties, matrix and
    /// tree yet).
    struct BioView {
        n_groups: i64,
        n_labels: i64,
        indptr: Vec<i64>,
        indices: Vec<i32>,
        counts: Vec<f64>,
        label_range: Vec<f64>,
        label_abundance: Vec<f64>,
        label_sample_count: Vec<f64>,
        abc_any_variant: i32,
        n_label_levels: i32,
        label_prefix: Vec<i32>,
        prefix_names: Vec<String>,
        labels_numeric: bool,
        label_values: Vec<f64>,
        exec_order: Vec<i32>,
        /// Pairwise mode (cluster matrices): phylo B and C as totals minus A.
        pairwise_mode: bool,
        /// Per-row labels of neighbour set 1, their group counts and samples, used instead of the groups'
        /// (the hierarchical mode of cluster nodes).
        has_row_labels: bool,
        row_indptr: Vec<i64>,
        row_labels: Vec<i32>,
        row_counts: Vec<f64>,
        row_samples: Vec<f64>,
        /// Label and group properties: per property its name, its distinct values (offsets into `keys`), their
        /// numbers and each element's value (-1 not set, -2 undefined; properties x elements).
        label_prop_names: Vec<String>,
        label_prop_key_off: Vec<i64>,
        label_prop_keys: Vec<String>,
        label_prop_values: Vec<f64>,
        label_prop_elem: Vec<i32>,
        group_prop_names: Vec<String>,
        group_prop_key_off: Vec<i64>,
        group_prop_keys: Vec<String>,
        group_prop_values: Vec<f64>,
        group_prop_elem: Vec<i32>,
        /// A label matrix: each label's row (-1 none), its size, values (NaN no value) and self-similarity.
        has_matrix: bool,
        label_mx: Vec<i32>,
        mx_n: i32,
        mx_values: Vec<f64>,
        mx_self_similarity: f64,
    }

    /// A join of Biodiverse's clustering: its number, the new node and its two children, the value and the
    /// matrix it came from.
    struct BioJoin {
        join_number: i32,
        name: String,
        child1: String,
        child2: String,
        value: f64,
        matrix_iter: i32,
    }

    /// Biodiverse's clustering: the elements of the matrix used for the nodes, the joins, the last join number
    /// and the root's value.
    struct BioClusterOut {
        terminals: Vec<String>,
        joins: Vec<BioJoin>,
        join_number: i32,
        min_value: f64,
    }

    /// A tree as the index engine takes it (the library's bio::TreeView): nodes in name order, Biodiverse's
    /// trimming to the labels, the totals and PhyloCom's steps.
    struct BioTree {
        n: i32,
        parent: Vec<i32>,
        length: Vec<f64>,
        child_ptr: Vec<i64>,
        child_idx: Vec<i32>,
        depth: Vec<i32>,
        terminal: Vec<u8>,
        in_trimmed: Vec<u8>,
        trimmed_child_count: Vec<i32>,
        total_length: f64,
        trimmed_total_length: f64,
        root: i32,
        label_node: Vec<i32>,
        node_label: Vec<i32>,
        n_terminals: i32,
        n_trimmed_terminals: i32,
        zero_length_count: i32,
        eq_full_total: f64,
        eq_trimmed_total: f64,
        eq_trimmed_length: f64,
        default_eq_len: f64,
        pc_steps: Vec<i32>,
        pc_vpd: bool,
        pc_seed: u64,
    }

    /// The indices of the processing groups: scalars (n x names) and lists (per list its rows' entries, offsets
    /// into the concatenation), the text keys.
    struct BioIndexOut {
        scalar_names: Vec<String>,
        scalars: Vec<f64>,
        list_names: Vec<String>,
        list_kinds: Vec<i32>,
        list_indptr: Vec<i64>,
        list_indptr_off: Vec<i64>,
        list_keys: Vec<f64>,
        list_values: Vec<f64>,
        list_entry_off: Vec<i64>,
        texts: Vec<String>,
    }

    /// Groups x labels counts (CSR) of a randomised basedata.
    struct BioCounts {
        indptr: Vec<i64>,
        indices: Vec<i32>,
        counts: Vec<f64>,
    }

    /// Least-cost paths: their cells, one after the other (offsets into them).
    struct PathsOut {
        cells: Vec<i64>,
        offsets: Vec<i64>,
    }

    /// Circuitscape's advanced mode on a raster: node currents and voltages of every cell.
    struct CircuitOut {
        current: Vec<f64>,
        voltage: Vec<f64>,
    }

    /// The cells of zones (polygons) as runs of one row, [x0, x1) in row y; zone z owns the runs offsets[z] ..
    /// offsets[z + 1].
    struct RunsOut {
        offsets: Vec<i64>,
        y: Vec<i32>,
        x0: Vec<i32>,
        x1: Vec<i32>,
    }

    /// Zonation's flexibility map per data cell: how far up and down the order a cell could move.
    struct PrioFlexOut {
        up: Vec<f32>,
        down: Vec<f32>,
    }

    /// Marxan's problem: per planning unit its cost and status (0 available, 1 initially in, 2 locked in, 3
    /// locked out), the features in it (offsets into spindex and amount, by unit), per feature its target,
    /// proportion target, SPF (below 0: Marxan's default) and occurrence target; per unit its fixed (external)
    /// boundary and its neighbours with their shared boundary (offsets into nb and nb_cost).
    struct MarxanData {
        cost: Vec<f64>,
        status: Vec<i32>,
        offset: Vec<i64>,
        spindex: Vec<i32>,
        amount: Vec<f64>,
        target: Vec<f64>,
        prop: Vec<f64>,
        spf: Vec<f64>,
        targetocc: Vec<i32>,
        fixedcost: Vec<f64>,
        nb_start: Vec<i64>,
        nb: Vec<i32>,
        nb_cost: Vec<f64>,
    }

    /// Marxan's input.dat settings.
    struct MarxanOptions {
        blm: f64,
        prop: f64,
        iterations: i64,
        tinit: f64,
        tcool: f64,
        titns: i64,
        repeats: i64,
        costthresh: f64,
        tpf1: f64,
        tpf2: f64,
        misslevel: f64,
        runmode: i32,
        heurtype: i32,
        itimptype: i32,
        connectivity_in: bool,
        seed: u32,
        /// The library's anneal solver (off: Marxan's runs): seconds for the runs (negative: none), penalties
        /// from a greedy cover, every run repaired, the schedule spread over the time limit, and a scale of every
        /// feature's penalty factor per run (empty: none).
        time_limit: f64,
        fast_penalties: bool,
        repair: bool,
        time_schedule: bool,
        spf_scale: Vec<f64>,
    }

    /// Marxan's runs: the reserves (runs x units: 0 out, 1 in, 2 locked in, 3 locked out), the best run, and per
    /// run the summary's figures (the final score; the cost, penalty and score as updated; the units, the
    /// boundary length, the shortfall, the features missing and the least proportion met); per feature its
    /// penalty and target.
    struct MarxanOut {
        solutions: Vec<i32>,
        best: i32,
        score: Vec<f64>,
        cost: Vec<f64>,
        penalty_total: Vec<f64>,
        incremental_score: Vec<f64>,
        pus: Vec<i64>,
        connectivity: Vec<f64>,
        shortfall: Vec<f64>,
        missing: Vec<i64>,
        mpm: Vec<f64>,
        penalty: Vec<f64>,
        target: Vec<f64>,
        unmet: i32,
        timed_out: bool,
    }

    /// ProxIRR's beta and gamma of every unit.
    struct ProxirrOut {
        beta: Vec<f64>,
        gamma: Vec<f64>,
    }

    /// The features x planning units matrix of raster units: every feature's total (of the whole raster, as
    /// terra adds it) and its amounts in the units (compressed rows: start, unit, amount).
    struct FeaturesOut {
        totals: Vec<f64>,
        start: Vec<i64>,
        index: Vec<i64>,
        value: Vec<f64>,
    }

    /// A multi-action problem's inputs as prioriactions's inputData() leaves them (internal ids from 0): the units'
    /// monitoring cost and status, the features' targets, their amounts (unit, feature, amount), the threats'
    /// boundary weights, the actions (unit, threat, amount, cost, status), the sensitivity (feature, threat; the
    /// deltas 4 x rows: delta1 for every row, then delta2...), the boundary (id1, id2, value).
    struct ActionsInput {
        n_units: i32,
        n_features: i32,
        n_threats: i32,
        monitoring_cost: Vec<f64>,
        unit_status: Vec<f64>,
        target_recovery: Vec<f64>,
        target_conservation: Vec<f64>,
        df_unit: Vec<i64>,
        df_feature: Vec<i64>,
        df_amount: Vec<f64>,
        blm_actions: Vec<f64>,
        act_unit: Vec<i64>,
        act_threat: Vec<i64>,
        act_amount: Vec<f64>,
        act_cost: Vec<f64>,
        act_status: Vec<f64>,
        sens_feature: Vec<i64>,
        sens_threat: Vec<i64>,
        sens_delta: Vec<f64>,
        has_boundary: bool,
        bnd_id1: Vec<i64>,
        bnd_id2: Vec<i64>,
        bnd_value: Vec<f64>,
    }

    /// prioriactions's problem(): maximizeBenefits (else minimizeCosts), the boundary's weight, the response
    /// curve (1-3), its pieces and their length, the budget.
    struct ActionsSettings {
        maximize: bool,
        blm: f64,
        curve: i32,
        segments: i32,
        step: f64,
        budget: f64,
    }

    /// prioriactions's model: rows compressed (start, column, value), the objective, the columns' bounds, the
    /// right sides and senses (0 <=, 1 >=, 2 =), the integer columns.
    struct ActionsModel {
        start: Vec<i64>,
        index: Vec<i64>,
        value: Vec<f64>,
        obj: Vec<f64>,
        lb: Vec<f64>,
        ub: Vec<f64>,
        rhs: Vec<f64>,
        sense: Vec<i32>,
        integer: Vec<u8>,
    }

    /// Every feature's distribution (units, threatened units) and its benefit by conservation and recovery: the
    /// most the actions can give, or a solution's.
    struct ActionsBenefit {
        dist: Vec<f64>,
        dist_threatened: Vec<f64>,
        conservation: Vec<f64>,
        recovery: Vec<f64>,
    }

    /// Every (feature, unit) pair in prioriactions's order, and whether a threat in the unit harms the feature.
    struct ActionsPairs {
        feature: Vec<i64>,
        unit: Vec<i64>,
        amount: Vec<f64>,
        threatened: Vec<u8>,
    }

    /// A MILP model: its rows compressed (start, column, value), the objective and the columns' bounds, the
    /// rows' bounds (-inf / inf open), the integer columns (1), the sense and a constant.
    struct MilpModel {
        start: Vec<i64>,
        index: Vec<i64>,
        value: Vec<f64>,
        obj: Vec<f64>,
        lb: Vec<f64>,
        ub: Vec<f64>,
        row_lo: Vec<f64>,
        row_hi: Vec<f64>,
        integer: Vec<u8>,
        maximize: bool,
        offset: f64,
    }

    /// The solver's settings: the relative gap, a time limit (seconds; inf none), presolve (choose, off, on),
    /// the LP relaxation only, a solution to start from (empty: none).
    struct SolveSettings {
        gap: f64,
        time_limit: f64,
        presolve: String,
        relaxation: bool,
        start: Vec<f64>,
    }

    /// The cut or closure engine's result: its status, the selection (0/1 per unit), its objective, the bound,
    /// the gap, the evaluations and the seconds.
    struct EngineOut {
        status: String,
        x: Vec<f64>,
        objective: f64,
        bound: f64,
        gap: f64,
        evaluations: i64,
        seconds: f64,
    }

    /// The solver's result: its status (optimal, time_limit, infeasible...), the solution, its objective, the
    /// bound and the gap.
    struct SolveOut {
        status: String,
        has_solution: bool,
        x: Vec<f64>,
        objective: f64,
        bound: f64,
        gap: f64,
    }

    /// A corridor network on the first `n` columns (the units): its source, its other terminals and its edges
    /// (each once, both directions usable).
    struct CorridorNet {
        n: i32,
        source: i32,
        sinks: Vec<i32>,
        tail: Vec<i32>,
        head: Vec<i32>,
    }

    /// A sparse matrix in compressed columns: start (columns + 1), row, value.
    struct CscOut {
        start: Vec<i64>,
        index: Vec<i64>,
        value: Vec<f64>,
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    struct ObservedPatches {
        cells: i64,
        expansion: f64,
        expansion_patches: i64,
        expansion_mean: f64,
        expansion_variance: f64,
        new_patches: i64,
        new_mean: f64,
        new_variance: f64,
    }

    // simulate bridge (landschaft-bb): MOLUSCE
    #[derive(Debug, Clone, PartialEq)]
    struct MolusceForecastOut {
        prediction: Vec<f64>,
        confidence: Vec<f64>,
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    struct MolusceChange {
        from: f64,
        to: f64,
        cells: i64,
    }

    #[derive(Debug, Clone, PartialEq)]
    struct MolusceStepOut {
        state: Vec<f64>,
        changed: Vec<MolusceChange>,
    }

    /// CLUMondo's settings of a run (the library's `ClumondoSettings`; empty vectors for the extensions not used).
    #[derive(Debug, Clone, PartialEq, Default)]
    struct ClumondoSettingsIn {
        nsys: i32,
        ndem: i32,
        allowed: Vec<i32>,
        lusconv: Vec<i32>,
        lusmatrix: Vec<f32>,
        weight: Vec<f32>,
        resistance: Vec<f32>,
        itermode: i32,
        mean_dev: f32,
        max_dev: f32,
        speed: f32,
        max_loops: i32,
        kind: Vec<i32>,
        dev_limit: Vec<f32>,
        nx: i64,
        patch_radius: Vec<i32>,
        patch_threshold: Vec<f32>,
        patch_min: Vec<i32>,
        pair_resistance: Vec<f32>,
        cap_pairs: Vec<u8>,
        cap_cells: Vec<i64>,
    }

    #[derive(Debug, Clone, PartialEq)]
    struct ClumondoYearOut {
        newco: Vec<i32>,
        age: Vec<i32>,
        supply: Vec<f64>,
        cells: Vec<i64>,
        loops: i32,
        converged: bool,
        max_diff: f32,
        mean_diff: f32,
        dem_elas: Vec<f32>,
    }

    /// FUTURES' settings (the library's `FuturesSettings`); the patch libraries flat, `patch_offsets` where each
    /// starts (and the end).
    #[derive(Debug, Clone, PartialEq, Default)]
    struct FuturesIn {
        rows: i64,
        cols: i64,
        nregions: i32,
        npot: i32,
        intercept: Vec<f64>,
        devpressure_coef: Vec<f64>,
        neighborhood: i32,
        approach: i32,
        gamma: f32,
        scaling: f32,
        patch_sizes: Vec<i32>,
        patch_offsets: Vec<i32>,
        single_column: bool,
        compactness_mean: f32,
        compactness_range: f32,
        num_neighbors: i32,
        seed_probability: bool,
        incentive: Vec<f32>,
        user_effects: bool,
        zone_ids: Vec<i32>,
        zone_regions: Vec<i32>,
        zone_effects: Vec<f32>,
        stringency: Vec<f32>,
        demand: Vec<f32>,
        nsteps: i32,
        seed: i64,
    }

    /// FUTURES' flood submodel (the library's `FuturesClimate`), maps flat (`present` false: none).
    #[derive(Debug, Clone, PartialEq, Default)]
    struct FuturesClimateIn {
        present: bool,
        depth_mode: bool,
        huc: Vec<i32>,
        nhuc: i32,
        huc_ids: Vec<i32>,
        flood_steps: Vec<i32>,
        probabilities: Vec<f32>,
        depths: Vec<f32>,
        flood_probability: Vec<f32>,
        hand: Vec<f32>,
        percentile: f32,
        adaptive_capacity: Vec<f32>,
        adaptation: Vec<i32>,
        levels: Vec<f64>,
        damage: Vec<f64>,
        ddf_region: Vec<i32>,
        response: Vec<f32>,
        stddev: f32,
        has_matrix: bool,
        from_ids: Vec<i32>,
        to_ids: Vec<i32>,
        matrix: Vec<f32>,
        population: Vec<f32>,
        region_ids: Vec<i32>,
    }

    /// A FUTURES run: the developed codes after each step (flat), cells per step and region, the floods.
    #[derive(Debug, Clone, PartialEq, Default)]
    struct FuturesOut {
        series: Vec<i32>,
        converted: Vec<i64>,
        overflow: Vec<i64>,
        warnings: Vec<i32>,
        adaptation: Vec<i32>,
        flood_steps: Vec<i32>,
        flood_hucs: Vec<i32>,
        flood_probabilities: Vec<f32>,
        moved: Vec<f32>,
        demand: Vec<f32>,
    }

    /// A neighbourhood function of CLUMondo (the library's `ClumondoNeighbourhood`).
    #[derive(Debug, Clone, PartialEq)]
    struct ClumondoNbIn {
        system: i32,
        weight: f32,
        kernel: Vec<f32>,
        radius: i32,
        from: Vec<u8>,
        constant: f32,
        coef_systems: Vec<i32>,
        coef_values: Vec<f32>,
    }

    /// The weights of one transition code for one factor (MOLUSCE's weights of evidence).
    #[derive(Debug, Clone, PartialEq)]
    struct MolusceFactor {
        categories: Vec<f64>,
        weights: Vec<f64>,
    }

    extern "Rust" {
        /// The index of two merged nodes against others (link_recalculate), called by the clustering.
        type ClusterRecalc;
        fn bio_recalculate(r: &mut ClusterRecalc, a: &str, b: &str, new_name: &str, checks: &Vec<String>) -> Vec<f64>;

        /// What a solve is told as it goes (the best objective, the bound, the gap and the seconds); false
        /// stops it.
        type SolveWatch;
        fn solve_watch(w: &mut SolveWatch, best: f64, bound: f64, gap: f64, seconds: f64) -> bool;
    }

    /// The links of a stream network: the link of each cell (1..n, 0 off the streams), each link's first and last
    /// cell and the link its last cell drains into (0: none).
    struct HydroLinks {
        link: Vec<i32>,
        start: Vec<i64>,
        end: Vec<i64>,
        down: Vec<i32>,
    }

    /// The class index of every cell of a land use map (-1 missing, -2 unknown code), and the first cell of an
    /// unknown code (-1: none).
    struct ServClasses {
        classes: Vec<i32>,
        first: i64,
    }

    /// Geomorphons: forms (0 none), ternary, positive and negative patterns (negative: none), and the measures
    /// (intensity, exposition, range, variance, elongation, azimuth, extend, width) one after the other, of
    /// `lengths` values each (0 when not asked for).
    struct GeomorphonsOut {
        forms: Vec<i32>,
        ternary: Vec<i32>,
        positive: Vec<i32>,
        negative: Vec<i32>,
        measures: Vec<f64>,
        lengths: Vec<i64>,
    }

    /// Hilltops: by summit (highest first), and the qualifying hill whose upper part holds each cell (-1: none).
    struct HilltopsOut {
        summit: Vec<i64>,
        base_cell: Vec<i64>,
        cells: Vec<i64>,
        top: Vec<f64>,
        base: Vec<f64>,
        height: Vec<f64>,
        mean_slope: Vec<f64>,
        line_slope: Vec<f64>,
        threshold: Vec<f64>,
        kind: Vec<i32>,
        qualifies: Vec<u8>,
        label: Vec<i32>,
    }

    /// The Patcher of a continuous state: the stock taken from each cell, the patch of each cell taken, the quota
    /// left (negative when exceeded), the patches and cells.
    struct ContinuousOut {
        taken: Vec<f64>,
        patch: Vec<i32>,
        remaining: f64,
        patches: i64,
        cells: i64,
    }

    /// The records SWAT+ keeps of a tag: (year, day of the year, object) keys and `width` values each.
    struct SwatRecords {
        tag: i32,
        width: i32,
        keys: Vec<i32>,
        values: Vec<f32>,
    }

    /// A SWAT+ run: what it printed and its daily records (the weather, tag 1) by tag, its warnings and the
    /// weather stations.
    struct SwatOut {
        prints: Vec<SwatRecords>,
        dumps: Vec<SwatRecords>,
        warnings: Vec<String>,
        stations: Vec<String>,
    }

    /// Points (or tracks) as their x and y.
    struct MovePoints {
        x: Vec<f64>,
        y: Vec<f64>,
    }

    /// amt's steps: the length, direction and turn angle at each location (the control steps: their ends' x in
    /// `sl`, y in `dir`, and their turn angles).
    struct MoveAmtSteps {
        sl: Vec<f64>,
        dir: Vec<f64>,
        ta: Vec<f64>,
    }

    /// fitdistrplus' gamma fit as amt's fit_distr makes it: shape, scale, the variances of (scale, shape)
    /// row-major (empty when the hessian is singular), Nelder-Mead's code and the log-likelihood.
    struct MoveGammaFit {
        shape: f64,
        scale: f64,
        vcov: Vec<f64>,
        fail: i32,
        loglik: f64,
    }

    /// The hard speed cap: each location's step speed, the flags of the fixes next to a step above the cap and
    /// below the jitter (1, 0; -1 for a fix left out) and the log-LR.
    struct MoveSpeedCap {
        speed: Vec<f64>,
        above: Vec<i8>,
        below: Vec<i8>,
        loglr: Vec<f64>,
    }

    /// The cells each step crosses (amt's extract_covariates_along, terra's extract of the line): step i has the
    /// cells [offsets[i], offsets[i + 1]) of `cell` (terra's 0-based numbers in terra's order, -1: the one NA row of a
    /// step outside the raster); `rank` is the position of each cell along the step.
    struct MoveAlong {
        offsets: Vec<i64>,
        cell: Vec<i64>,
        rank: Vec<i64>,
    }

    /// The neighbourhoods of the segments of mt_corridor: each segment's azimuth (radians) and circular variance
    /// (NaN with fewer than two neighbours), and the neighbours of segment i in `index[offset[i]..offset[i + 1]]`
    /// (segments, ascending, itself included).
    struct MoveNeighbours {
        azimuth: Vec<f64>,
        circvar: Vec<f64>,
        offset: Vec<i64>,
        index: Vec<i32>,
    }

    /// The cells of a UD inside its volume contour (ascending, 0-based, row-major) and their weights (sum 1).
    struct MoveUdCells {
        cells: Vec<i64>,
        weights: Vec<f64>,
    }

    /// emdist's exact distance and whether the solver stopped at its iteration limit.
    struct MoveEmdExact {
        distance: f64,
        hit_max_iter: bool,
    }

    /// KernSmooth's bkde2D estimate on m1 x m2 points (the first index fastest) and whether R warns that the
    /// binning grid is too coarse for the bandwidth.
    struct MoveBkde {
        fhat: Vec<f64>,
        coarse: bool,
    }

    /// hr_locoh's neighbours: those of point i (0-based) are `ids[offset[i]..offset[i + 1]]`.
    struct MoveLocohNeighbours {
        offset: Vec<i64>,
        ids: Vec<i64>,
    }

    /// The lines of R's contourLines at one level: `ok` is false when all the values are equal; line k holds the
    /// vertices `start[k]..start[k + 1]` of `xy` (x, y pairs).
    struct MoveContour {
        ok: bool,
        start: Vec<i64>,
        xy: Vec<f64>,
    }

    /// The dBBMM motion variance of a track: per location (NaN where no window covers it), the windows that cover
    /// each, and the 1-based position of the break of each window that has one.
    struct MoveDbbmmVariance {
        variance: Vec<f64>,
        n_estim: Vec<i32>,
        break_pos: Vec<i32>,
    }

    /// The dBGB's standard deviations along and across the bridge per location (NaN where no window covers it) and
    /// the windows that cover each.
    struct MoveDbgbVariance {
        para_sd: Vec<f64>,
        orth_sd: Vec<f64>,
        n_estim: Vec<i32>,
    }

    /// A location error with its missing values filled; `status` 0 filled (or none missing), 1 every value missing,
    /// 2 `approx` with fewer than two known values (the values are then as given).
    struct MoveImputed {
        values: Vec<f64>,
        status: i32,
    }

    /// survival's coxexact.fit of a conditional logistic regression (the library's move_issf_fit): the matrices are
    /// column-major (p x p).
    struct MoveIssfFit {
        coef: Vec<f64>,
        var: Vec<f64>,
        coef_scaled: Vec<f64>,
        var_scaled: Vec<f64>,
        u: Vec<f64>,
        means: Vec<f64>,
        rescale: Vec<f64>,
        loglik0: f64,
        loglik1: f64,
        score: f64,
        flag: i32,
        iter: i32,
    }

    /// A simulation from a step selection model (the library's move_sim_* spec): the distributions the candidate
    /// steps are drawn from, the covariate layers (row-major from the top row, NaN for no data; `dims` ny, nx and
    /// `grids` xmin, xmax, ymin, ymax, xres, yres for each), the study area (xmin, xmax, ymin, ymax) and the formula as
    /// programs of reverse Polish operations (see the library's move/simulate.hpp).
    struct MoveSimSpec {
        sl_name: String,
        ta_name: String,
        sl_par: Vec<f64>,
        ta_par: Vec<f64>,
        bbox: Vec<f64>,
        n_control: i64,
        tolerance_outside: f64,
        values: Vec<f64>,
        dims: Vec<i64>,
        grids: Vec<f64>,
        var_ptr: Vec<i32>,
        op: Vec<i32>,
        arg: Vec<f64>,
        var_factor: Vec<i32>,
        level_ptr: Vec<i32>,
        level: Vec<f64>,
        col_ptr: Vec<i32>,
        col_var: Vec<i32>,
        col_level: Vec<i32>,
        coef: Vec<f64>,
    }

    /// One cycle of redistribution_kernel: `status` 0 drawn, 1 candidates outside the study area, 2 no candidate with a
    /// weight.
    struct MoveSimKernel {
        status: i32,
        x: Vec<f64>,
        y: Vec<f64>,
    }

    /// simulate_path: `status` as above, `done` the steps made; x and y have n_steps + 1 values (NaN after a stop).
    struct MoveSimPath {
        status: i32,
        done: i64,
        x: Vec<f64>,
        y: Vec<f64>,
    }

    /// suncalc's sunrise, sunset, dawn and dusk (seconds since 1970, NaN when the sun does not reach them).
    struct MoveSun {
        sunrise: Vec<f64>,
        sunset: Vec<f64>,
        dawn: Vec<f64>,
        dusk: Vec<f64>,
    }

    /// Dinamica's cost map from the nearest source and the predecessor directions (empty when not asked for).
    struct FrictionOut {
        cost: Vec<f64>,
        dir: Vec<u8>,
    }

    unsafe extern "C++" {
        include!("terraflux-ls-sys/shim/shim.h");

        /// R's random number generator (Mersenne-Twister, set.seed), as lulcc and terraflux-py draw from it.
        #[namespace = "nlm"]
        type RRng;

        /// Zonation's quantized feature data.
        #[namespace = "prio"]
        #[cxx_name = "Data"]
        type PrioData;

        fn set_threads(n: i32);
        fn max_threads() -> i32;
        fn rrng_new(seed: i32) -> UniquePtr<RRng>;
        fn rrng_unif_rand(rng: Pin<&mut RRng>) -> f64;
        fn rrng_runif(rng: Pin<&mut RRng>, n: usize) -> Vec<f64>;
        /// R's sample.int(n, size, replace, prob) (1-based; no prob when empty).
        fn rrng_sample_int(rng: Pin<&mut RRng>, n: i64, size: i64, replace: bool, prob: &[f64]) -> Result<Vec<i64>>;
        /// R's stats::kmeans of an m x p table (row-major) with k centres drawn by R's generator (algorithm 1
        /// Hartigan-Wong, 2 Lloyd, 3 MacQueen): every row's cluster (1-based).
        #[allow(clippy::too_many_arguments)]
        fn sdm_kmeans(
            rng: Pin<&mut RRng>,
            x: &[f64],
            m: i64,
            p: i64,
            k: i32,
            iter_max: i32,
            nstart: i32,
            algorithm: i32,
        ) -> Result<Vec<i32>>;
        /// usdm's VIF (1 / (1 - R^2), R's lm and summary.lm) of the columns `which` of an n x m table (row-major).
        fn sdm_vif(table: &[f64], n: i64, m: i64, which: &[i64]) -> Result<Vec<f64>>;
        /// gstat's sample variogram with given class bounds: per class the pairs, their mean distance and the
        /// semivariance, one after the other.
        fn sdm_sample_variogram(x: &[f64], y: &[f64], z: &[f64], bounds: &[f64], lonlat: bool) -> Result<Vec<f64>>;
        /// gstat's fit.variogram (method 7) of a nugget plus one model: nugget, partial sill, range and the sum
        /// of squared errors (empty when it fails).
        #[allow(clippy::too_many_arguments)]
        fn sdm_fit_variogram(
            model: &str,
            kappa: f64,
            dist: &[f64],
            gamma: &[f64],
            np: &[f64],
            nugget: f64,
            psill: f64,
            range: f64,
        ) -> Result<Vec<f64>>;
        /// R's sd (80-bit mean and sum of squares).
        fn sdm_r_sd(x: &[f64]) -> f64;
        /// spThin's thin.algorithm on lon/lat records (great-circle distances of fields::rdist.earth), after
        /// set.seed(seed).
        fn sdm_thin_spthin(lon: &[f64], lat: &[f64], max_km: f64, reps: i32, seed: i32) -> Result<ThinOut>;
        /// The circles of radius d (metres; degrees for planar) around each point: geosphere (destPoint's 73
        /// vertices, the poles and the antimeridian handled), terra (terra's point buffer, 40 vertices) or
        /// planar (GEOS's buffer of a point).
        fn sdm_circles(lon: &[f64], lat: &[f64], d: f64, kind: &str) -> Result<CirclesOut>;
        /// CoordinateCleaner's outlier statistic of each record: the mean (or least) haversine distance in km to
        /// the records of its species at other places.
        fn sdm_outlier_statistic(lon: &[f64], lat: &[f64], use_min: bool) -> Result<Vec<f64>>;
        /// GeographicLib's direct geodesic problem on WGS84 (its C library, geod_direct): the point at distance s
        /// (metres) from each point at azimuth azi (degrees), lon and lat interleaved.
        /// The pieces (subgrids of at most `max_cells` cells) of a feature's box on the grid (xmin, ymin, xmax, ymax,
        /// dx, dy; ny x nx), as lsio::exact_sums cuts it.
        #[allow(clippy::too_many_arguments)]
        fn io_exact_piece_count(
            grid: &[f64],
            ny: i64,
            nx: i64,
            xy: &[f64],
            ring_offsets: &[i64],
            polygon_offsets: &[i64],
            max_cells: i64,
        ) -> Result<i64>;
        /// Piece `k` of a feature's coverage.
        #[allow(clippy::too_many_arguments)]
        fn io_exact_piece(
            grid: &[f64],
            ny: i64,
            nx: i64,
            xy: &[f64],
            ring_offsets: &[i64],
            polygon_offsets: &[i64],
            max_cells: i64,
            k: i64,
        ) -> Result<ExactPiece>;
        /// lulcc's ThreeMapComparison table of one resolution (Rules 1-4; the totals NaN) from the cells of each of
        /// the n classes per block of the three maps (n x blocks, row-major) and the cells with a value per block:
        /// (n + 1)^2 x (n + 1), row-major.
        /// r.mfilter as r.futures.devpressure runs it: sum(w * v) over the (2 size + 1)^2 window in row order (any
        /// null in the window gives null), the cells within `size` of the edges keep their value; as floats.
        fn sim_futures_mfilter(input: &[f64], rows: i64, cols: i64, matrix: &[f64], size: i32) -> Result<Vec<f32>>;
        fn sim_tmc_table(n: i32, x: &[f64], x1: &[f64], y1: &[f64], w: &[f64]) -> Result<Vec<f64>>;
        fn sdm_geod_direct(lon: &[f64], lat: &[f64], azi: &[f64], s: &[f64]) -> Result<Vec<f64>>;
        /// The same on the cells of a grid with their counts of records (cc_outl's raster variant).
        fn sdm_outlier_statistic_weighted(
            lon: &[f64],
            lat: &[f64],
            count: &[f64],
            within: f64,
            use_min: bool,
        ) -> Result<Vec<f64>>;
        /// Geodesic distances on WGS84 (GeographicLib's inverse, as the R package raster computes them).
        fn cost_geodesic(lon1: &[f64], lat1: &[f64], lon2: &[f64], lat2: &[f64]) -> Result<Vec<f64>>;

        fn map_classes(values: &[f64]) -> Vec<f64>;
        fn crosstab(a: &[f64], b: &[f64], classes_a: &[f64], classes_b: &[f64]) -> Result<Vec<i64>>;
        fn r_sum(x: &[f64]) -> f64;
        fn focal_mean(x: &[f64], ny: i64, nx: i64, w: &[f64], wy: i32, wx: i32) -> Result<Vec<f64>>;
        fn distance_exact(origin: &[u8], ny: i64, nx: i64, res: f64) -> Result<Vec<f64>>;
        fn nlm_random_cluster(seed: i32, ny: i64, nx: i64, p: f64, ai: &[f64], neighbourhood: i32) -> Result<Vec<f64>>;
        fn nlm_gaussian_field(
            seed: i32,
            ny: i64,
            nx: i64,
            autocorr_range: f64,
            mag_var: f64,
            nug: f64,
            mean: f64,
        ) -> Result<Vec<f64>>;
        fn nlm_fbm(seed: i32, ny: i64, nx: i64, fract_dim: f64) -> Result<Vec<f64>>;
        /// A scenario of a habitat graph of pairs pi < pj with values (kind 0 distance, 1 probability, 2 link):
        /// The library's conn_analyse.
        #[allow(clippy::too_many_arguments)]
        fn conn_analyse(
            pi: &[i32],
            pj: &[i32],
            value: &[f64],
            area: &[f64],
            kind: i32,
            threshold: f64,
            probability: f64,
            pij_min: f64,
            expand_limit: f64,
            conefor: bool,
            links: bool,
            probabilities: bool,
            importance: bool,
            edges: bool,
            betweenness: bool,
        ) -> Result<ConnAnalysis>;
        /// The shortest path lengths between all nodes of a scenario (hops, or -log p*), n x n.
        #[allow(clippy::too_many_arguments)]
        fn conn_all_pairs(
            pi: &[i32],
            pj: &[i32],
            value: &[f64],
            n: i32,
            kind: i32,
            threshold: f64,
            probability: f64,
            pij_min: f64,
            expand_limit: f64,
            conefor: bool,
            links: bool,
        ) -> Result<Vec<f64>>;
        /// The length of the edge each pair makes (1 for a link, -log p), NaN for none.
        #[allow(clippy::too_many_arguments)]
        fn conn_pair_lengths(
            value: &[f64],
            kind: i32,
            threshold: f64,
            probability: f64,
            pij_min: f64,
            conefor: bool,
            links: bool,
            cut: bool,
        ) -> Result<Vec<f64>>;
        /// The gains when candidate k joins the nodes cand_node[cand_start[k]..cand_start[k + 1]].
        #[allow(clippy::too_many_arguments)]
        fn conn_addition_gains(
            d: &[f64],
            area: &[f64],
            cand_start: &[i64],
            cand_node: &[i32],
            cand_len: &[f64],
            cand_area: &[f64],
            hops: bool,
        ) -> Result<ConnGains>;
        /// The gains when an edge ea[k] - eb[k] of length elen[k] is added.
        fn conn_edge_gains(
            d: &[f64],
            area: &[f64],
            ea: &[i32],
            eb: &[i32],
            elen: &[f64],
            hops: bool,
        ) -> Result<ConnGains>;
        /// The nodes of a raster of patch ids (ny x nx; na 1 outside, or empty), Makurhini's nodesfile.
        #[allow(clippy::too_many_arguments)]
        fn conn_raster_nodes(
            values: &[i32],
            na: &[u8],
            ny: i64,
            nx: i64,
            extent: [f64; 4],
            centroids: bool,
            keep_index: bool,
        ) -> Result<ConnRasterNodes>;
        /// The distances between points (GEOS's sqrt(dx dx + dy dy)), the pairs up to max_distance.
        fn conn_point_distances(x: &[f64], y: &[f64], max_distance: f64) -> Result<ConnPairs>;
        /// The edge-to-edge distances between the patches of a node raster (cells resx x resy).
        fn conn_raster_edge_distances(
            node: &[i32],
            n_nodes: i32,
            ny: i64,
            nx: i64,
            resx: f64,
            resy: f64,
            max_distance: f64,
        ) -> Result<ConnPairs>;
        /// GDAL's areas of polygons (closed rings [ring_start[r], ring_start[r + 1]), the rings of each polygon,
        /// the polygons of each geometry).
        fn conn_gdal_areas(
            x: &[f64],
            y: &[f64],
            ring_start: &[i64],
            poly_start: &[i64],
            geom_start: &[i64],
        ) -> Result<Vec<f64>>;
        /// gdistance's least-cost distances between nodes in cells (-1 outside) over a resistance (extent xmin,
        /// xmax, ymin, ymax; function 0 Makurhini's 1 / destination, 1 the mean), up to max_cost.
        #[allow(clippy::too_many_arguments)]
        fn conn_least_cost(
            resistance: &[f64],
            ny: i64,
            nx: i64,
            extent: [f64; 4],
            node_cell: &[i64],
            directions: i32,
            function: i32,
            max_cost: f64,
            max_threads: i32,
        ) -> Result<ConnPairs>;
        /// gdistance's conductance graph of a resistance (function as conn_least_cost).
        fn conn_conductance(
            resistance: &[f64],
            ny: i64,
            nx: i64,
            extent: [f64; 4],
            directions: i32,
            function: i32,
        ) -> Result<ConnConductance>;
        /// samc's transient part of a resistance and an absorption raster (function as conn_least_cost).
        fn conn_samc_transitions(
            resistance: &[f64],
            absorption: &[f64],
            ny: i64,
            nx: i64,
            directions: i32,
            function: i32,
        ) -> Result<ConnSamc>;
        /// The rows and columns `targets` of (I - Q)^-1, Q the m x m matrix of the entries (from, to, q) summed
        /// (Eigen's sparse LU with COLAMD ordering): k x k, row-major.
        fn samc_inverse_block(m: i64, from: &[i32], to: &[i32], q: &[f64], targets: &[i64]) -> Result<Vec<f64>>;
        /// igraph's betweenness and the closeness sums on edges of the given lengths (`unit`: every edge 1).
        fn conn_centrality(pi: &[i32], pj: &[i32], length: &[f64], n: i32, unit: bool) -> Result<ConnCentrality>;
        /// mop's distances: for each row of g (ng x p), the mean of its k smallest Euclidean distances to the rows
        /// of m (nm x p), R's mean; `squared` the squared distances.
        fn sdm_knn_mean_distance(
            m: &[f64],
            nm: i64,
            g: &[f64],
            ng: i64,
            p: i64,
            k: i64,
            squared: bool,
        ) -> Result<Vec<f64>>;
        /// maxnet's maxnet on n rows: the continuous variables column after column (cont), the factors' level
        /// codes column after column (cat: 0.., -1 missing), their levels, p 1 presence or 0 background.
        #[allow(clippy::too_many_arguments)]
        fn sdm_maxnet_fit(
            cont: &[f64],
            cat: &[i32],
            n: i64,
            n_levels: &[i32],
            p: &[f64],
            classes: &str,
            regmult: f64,
            add_samples_to_background: bool,
        ) -> Result<MaxnetFit>;
        /// maxnet's predict of the features with a nonzero coefficient (type 0 link, 1 exponential, 2 cloglog,
        /// 3 logistic), the data as for sdm_maxnet_fit (cat -2 a level unseen in training).
        #[allow(clippy::too_many_arguments)]
        fn sdm_maxnet_predict(
            kind: &[i32],
            var: &[i32],
            var2: &[i32],
            pk1: &[f64],
            pk2: &[f64],
            betas: &[f64],
            feature_min: &[f64],
            feature_max: &[f64],
            var_min: &[f64],
            var_max: &[f64],
            alpha: f64,
            entropy: f64,
            cont: &[f64],
            cat: &[i32],
            n: i64,
            n_levels: &[i32],
            clamp: bool,
            output: i32,
        ) -> Result<Vec<f64>>;
        /// R's as.character of a double (15 significant digits).
        fn sdm_r_as_character(x: f64) -> String;
        /// R's cor(x, y) of two vectors (Pearson's, or Kendall's tau).
        fn sdm_r_cor2(x: &[f64], y: &[f64], kendall: bool) -> Result<f64>;
        /// R's colMeans of an n x p table (row-major): one 80-bit pass, divided in 80 bits.
        fn sdm_r_colmeans(x: &[f64], n: i64, p: i64) -> Result<Vec<f64>>;
        /// NLMR's util_rescale (a copy): (x - min) / (max - min), 0 when min and max are all.equal.
        fn nlm_rescale(x: &[f64]) -> Vec<f64>;
        /// nlm_random before rescaling: runif by column.
        fn nlm_random(seed: i32, ny: i64, nx: i64) -> Result<Vec<f64>>;
        /// nlm_percolation: 1 where runif < prob (by column), else 0.
        fn nlm_percolation(seed: i32, ny: i64, nx: i64, prob: f64) -> Result<Vec<f64>>;
        /// nlm_planargradient (`edge` false) or nlm_edgegradient (true), rescaled or not.
        fn nlm_planar_gradient(ny: i64, nx: i64, direction: f64, rescale: bool, edge: bool) -> Result<Vec<f64>>;
        /// The distance of every cell to the nearest with origin != 0: method 0 GDAL's proximity (cells times
        /// res, float32), 1 terra's haversine on a lon/lat grid, 2 exact Euclidean times res.
        #[allow(clippy::too_many_arguments)]
        fn nlm_distance(
            origin: &[u8],
            ny: i64,
            nx: i64,
            method: i32,
            res: f64,
            xmin: f64,
            ymax: f64,
            xres: f64,
            yres: f64,
        ) -> Result<Vec<f64>>;
        /// R's cumsum of doubles (80-bit accumulation).
        fn nlm_r_cumsum(x: &[f64]) -> Vec<f64>;
        /// base::cut(x, breaks, include.lowest = TRUE, labels = FALSE) (breaks sorted, unique): NaN outside.
        fn nlm_cut(x: &[f64], breaks: &[f64]) -> Vec<f64>;
        /// NLMR's rcpp_get_jenksbreaks on sorted values: k + 1 breaks.
        fn nlm_jenks_breaks(sorted: &[f64], k: i32) -> Result<Vec<f64>>;
        /// nlm_curds: 1 curds, 0 matrix on a size x size grid (size the product of the steps); no wheyes when
        /// `with_wheyes` is false.
        fn nlm_curds(seed: i32, curds: &[f64], steps: &[i64], wheyes: &[f64], with_wheyes: bool) -> Result<Vec<f64>>;
        /// NLMR's rcpp_mpd on a size x size map, with each step's deviation.
        fn nlm_mpd(size: i64, rand_dev: &[f64], seed: u32, torus: bool) -> Result<Vec<f64>>;
        /// NLMR's rcpp_neigh: categories 0..n_categories.
        #[allow(clippy::too_many_arguments)]
        fn nlm_neigh(
            ny: i64,
            nx: i64,
            n_categories: i32,
            cells_per_cat: &[i64],
            neighbourhood: i32,
            p_neigh: f32,
            p_empty: f32,
            seed: u32,
        ) -> Result<Vec<f64>>;
        /// NLMR's rcpp_randomrectangularcluster.
        fn nlm_random_rectangular_cluster(ny: i64, nx: i64, minl: i32, maxl: i32, seed: u32) -> Result<Vec<f64>>;
        /// nlm_mosaicfield before rescaling (n 0: only the infinite field).
        #[allow(clippy::too_many_arguments)]
        fn nlm_mosaic_field(
            seed: i32,
            ny: i64,
            nx: i64,
            n: i32,
            nlmr_compat: bool,
            mean: f64,
            sd: f64,
            collect: bool,
            infinit: bool,
        ) -> Result<NlmMosaicOut>;
        /// nlm_mosaictess's germs (sf::st_sample) and their values (runif).
        fn nlm_tess_germs(seed: i32, germs: i64, width: f64, height: f64) -> Result<NlmGermsOut>;
        /// nlm_mosaicgibbs's germs (spatstat's rSSI, giving up after `giveup` attempts) and shuffled classes.
        fn nlm_gibbs_germs(
            seed: i32,
            germs: i64,
            r: f64,
            patch_classes: i32,
            width: f64,
            height: f64,
            giveup: i32,
        ) -> Result<NlmGermsOut>;
        /// The value of the nearest germ at every cell centre (cells of side 1 from (0, 0), first row on top).
        fn nlm_nearest_germ_raster(x: &[f64], y: &[f64], v: &[f64], ny: i64, nx: i64) -> Result<Vec<f64>>;
        fn mspa(input: &[u8], ny: i64, nx: i64, connectivity: i32, edge_width: i32, internal: bool) -> Result<Vec<u8>>;
        fn fad(input: &[u8], ny: i64, nx: i64, window: i32) -> Result<FadOut>;
        fn fad_multiscale(input: &[u8], ny: i64, nx: i64, windows: &[i32]) -> Result<FadScalesOut>;
        fn fad_density(input: &[u8], ny: i64, nx: i64, window: i32, gtb_codes: bool) -> Result<Vec<u8>>;
        fn clustering_fac(input: &[u8], ny: i64, nx: i64, window: i32, gtb_codes: bool) -> Result<Vec<u8>>;
        fn grayspatcon_fos(input: &[u8], ny: i64, nx: i64, metric: i32, window: i32) -> Result<Vec<u8>>;
        fn spa(input: &[u8], ny: i64, nx: i64, variant: i32) -> Result<SpaOut>;
        fn accounting(
            input: &[u8],
            ny: i64,
            nx: i64,
            connectivity: i32,
            thresholds: &[i64],
            highlight_largest: bool,
        ) -> Result<AccountingOut>;
        fn contagion_pff(input: &[u8], ny: i64, nx: i64, window: i32) -> Result<Vec<u8>>;
        fn spatial_entropy(input: &[u8], ny: i64, nx: i64) -> Result<EntropyOut>;
        fn spatial_entropy_map(input: &[u8], ny: i64, nx: i64, window: i32) -> Result<Vec<f32>>;
        fn landscape_mosaic(input: &[u8], ny: i64, nx: i64, window: i32, classes: i32) -> Result<Vec<u8>>;
        fn landscape_mosaic_stats(lm103: &[u8], ny: i64, nx: i64) -> Result<MosaicStatsOut>;
        fn gray_convolution(
            input: &[u8],
            ny: i64,
            nx: i64,
            metric: &str,
            window: i32,
            mask_missing: bool,
        ) -> Result<Vec<f32>>;
        fn parcellation(input: &[u8], ny: i64, nx: i64, connectivity: i32) -> Result<ParcellationOut>;
        fn contortion(input: &[u8], ny: i64, nx: i64, min_area: i64) -> Result<Vec<u32>>;
        /// stable background, gain, loss, stable foreground, missing, cells with data
        fn simple_change(a: &[u8], b: &[u8], ny: i64, nx: i64) -> Result<ChangeOut>;
        /// the foreground at 1 and 2, the net change, stable background, stable foreground, gain, loss, spurious
        /// and missing cells; the elasticity
        fn morphological_change(a: &[u8], b: &[u8], ny: i64, nx: i64) -> Result<ChangeOut>;
        /// foreground gained and lost, stable background, common foreground, in the same class and in another;
        /// the % of fragmentation decreasing and increasing; the 6 x 6 matrix of the classes (rare..intact)
        fn fos_change(a: &[u8], b: &[u8], ny: i64, nx: i64) -> Result<ChangeOut>;
        /// GTB's Change -> FAD Multiscale counts of one scale between two FAD maps: the 7 x 7 class matrix (background,
        /// rare .. intact), and the foreground at A and B, in both, the sums of the foreground's FAD at A and B, the
        /// cells with data at A and B.
        fn fad_change_counts(a: &[u8], b: &[u8], ny: i64, nx: i64) -> Result<ChangeOut>;
        fn euclidean_distance(input: &[u8], ny: i64, nx: i64) -> Result<DistanceOut>;
        /// GTB's Restoration Status (RSS) of a map coded 0 missing, 1 background, 2 foreground: data area, objects,
        /// habitat (eca_max), the largest object, APS, CNOA, ECA, DOC, the restoration potential, RAC.
        fn restoration_status(input: &[u8], ny: i64, nx: i64) -> Result<Vec<f64>>;
        /// GTB's cost distance from the sources (> 0) across a resistance (0 impassable), 8 neighbours.
        fn cost_distance(resistance: &[u8], sources: &[u8], ny: i64, nx: i64) -> Result<Vec<f32>>;
        /// GTB's least-cost path between markers A and B (> 0), with a distance map (empty: none).
        fn least_cost_path(resistance: &[u8], a: &[u8], b: &[u8], distance: &[f32], ny: i64, nx: i64)
        -> Result<LcpOut>;
        /// GTB's ggeo: the symmetric geodesic time from the cells ref == 1 across the mask (a step p -> q costs
        /// m[p] + m[q]); ref == 3 and the image's frame not crossed; unreached UINT32_MAX.
        fn geodesic_time(mask: &[u8], reference: &[u8], ny: i64, nx: i64) -> Result<Vec<u32>>;
        /// miallib's binOIthin_FIFO: anchored order-independent homotopic thinning of a binary image.
        fn thin_anchored(input: &[u8], stype: i32, anchor: &[u8], ny: i64, nx: i64) -> Result<Vec<u8>>;
        /// IDL's MORPH_DISTANCE (NEIGHBOR_SAMPLING=3) as GTB uses it: quasi-Euclidean, of the zero cells to the
        /// nearest non-zero (background) or of the non-zero to the nearest zero.
        fn morph_distance(mask: &[u8], ny: i64, nx: i64, background: bool) -> Result<Vec<f32>>;
        /// GTB's Influence Zones (proximity false; `buffer` the background buffer's width) or Proximity (`buffer`
        /// the largest proximity marked) of a map coded 0 missing, 1 background, 2 foreground; IDL's quasi-Euclidean
        /// MORPH_DISTANCE.
        fn influence(
            input: &[u8],
            ny: i64,
            nx: i64,
            min_area: i64,
            core_buffer: i32,
            buffer: i32,
            proximity: bool,
        ) -> Result<InfluenceOut>;
        /// The human footprint after restoring the shares `restored` with `reduction` per unit (at least 0).
        fn rest_footprint(hfi: &[f64], reduction: &[f64], restored: &[f64], ny: i64, nx: i64) -> Result<Vec<f64>>;
        fn rest_intactness(
            hfi: &[f64],
            ny: i64,
            nx: i64,
            gamma: f64,
            beta: f64,
            z: f64,
            radius: i32,
            dx: f64,
            dy: f64,
        ) -> Result<Vec<f64>>;
        fn rest_intactness_gradient(
            hfi: &[f64],
            reduction: &[f64],
            ny: i64,
            nx: i64,
            gamma: f64,
            beta: f64,
            z: f64,
            radius: i32,
            dx: f64,
            dy: f64,
        ) -> Result<Vec<f64>>;
        /// A concave upper bound of the total intactness over the plans whose footprint reductions lie in
        /// [tlo, thi] per cell (the secant of every pair of a window).
        fn rest_intactness_secant(
            h0: &[f64],
            tlo: &[f64],
            thi: &[f64],
            ny: i64,
            nx: i64,
            gamma: f64,
            beta: f64,
            z: f64,
            radius: i32,
            dx: f64,
            dy: f64,
        ) -> Result<SecantOut>;
        fn rest_original_vegetation(
            natural: &[f64],
            k: i32,
            anthropic: &[f64],
            m: i32,
            n: i64,
            past: &[f64],
            ecoregion: &[f64],
            domain: &[u8],
            fill: &[u8],
            threshold: f64,
            restore_current: bool,
        ) -> Result<VegetationOut>;
        fn rest_habitat(
            current: &[f64],
            original: &[f64],
            area: &[f64],
            n: i64,
            k: i32,
            range_ptr: &[i64],
            range_idx: &[i64],
            suitable: &[u8],
            ns: i64,
        ) -> Result<HabitatOut>;
        fn rest_habitat_gain(
            restore: &[f64],
            area: &[f64],
            n: i64,
            k: i32,
            range_ptr: &[i64],
            range_idx: &[i64],
            suitable: &[u8],
            ns: i64,
            domain: &[u8],
        ) -> Result<GainOut>;
        fn prio_stats(
            values: &[f32],
            layers: i32,
            ny: i64,
            nx: i64,
            nodata: &[f32],
            extract: &[f32],
            thresholds: &[f32],
            area: &[u8],
        ) -> Result<PrioStatsOut>;
        /// Zonation's quantized data of the layers given (those with data); filled once (finished), then
        /// transformed before the ranking.
        fn prio_data_new(
            nodata: &[f32],
            extract: &[f32],
            thresholds: &[f32],
            max_values: &[f32],
            keep_zeros: &[u8],
            bits: i32,
        ) -> Result<UniquePtr<PrioData>>;
        fn prio_data_set_conditions(data: Pin<&mut PrioData>, condition: &[i32], renormalize: &[u8]) -> Result<()>;
        /// The layers (layers, ny, nx), their conditions (conditions, ny, nx; empty: none), Zonation's blocks of
        /// rows (0: one); the data finished.
        fn prio_data_add(
            data: Pin<&mut PrioData>,
            values: &[f32],
            ny: i64,
            nx: i64,
            area: &[u8],
            conditions: &[f32],
            block_rows: i64,
        ) -> Result<()>;
        /// The cells with data (their index in the map, row-major).
        fn prio_data_cells(data: &PrioData) -> Vec<i64>;
        fn prio_data_info(data: &PrioData) -> PrioDataInfo;
        /// A layer per data cell, quantized or scaled (to the sum-normalized values), `missing` without data.
        fn prio_data_layer(data: &PrioData, layer: i32, scaled: bool, missing: f32) -> Result<Vec<f64>>;
        /// A layer replaced by transformed values per data cell, its level becoming `level`; the quantization
        /// error (%).
        fn prio_data_replace_layer(data: Pin<&mut PrioData>, layer: i32, values: &[f32], level: f64) -> Result<f64>;
        /// Zonation's retention (kind 0 absolute values, 1 fractions per data cell, 2 the fraction everywhere); the
        /// cells clipped.
        fn prio_data_retain(
            data: Pin<&mut PrioData>,
            layer: i32,
            kind: i32,
            values: &[f32],
            fraction: f32,
        ) -> Result<i64>;
        /// Zonation's pre-processing map per data cell: the sum of mult (times weights) times the values,
        /// sum-normalized or scaled back to the inputs.
        fn prio_data_preprocessing(data: &PrioData, mult: &[f32], weights: &[f32], unscaled: bool) -> Result<Vec<f32>>;
        fn prio_data_scale_level(data: Pin<&mut PrioData>, layer: i32, factor: f64) -> Result<()>;
        /// The quantized values of a layer where it has data (truncated to the storage type).
        fn prio_data_set_layer_values(data: Pin<&mut PrioData>, layer: i32, values: &[f32]) -> Result<()>;
        fn prio_rank(
            data: &PrioData,
            settings: &PrioSettings,
            ny: i64,
            nx: i64,
            cost: &[f64],
            hmask: &[f64],
            solution: &[f64],
        ) -> Result<PrioRankOut>;
        #[allow(clippy::too_many_arguments)]
        fn prio_flexibility(
            data: &PrioData,
            settings: &PrioSettings,
            ny: i64,
            nx: i64,
            cost: &[f64],
            hmask: &[f64],
            order: &[u32],
            curve_rank: &[f32],
            curve_levels: &[f32],
            curve_interval: i64,
            max_error: f64,
            up: bool,
            down: bool,
        ) -> Result<PrioFlexOut>;
        /// The cells of polygons on an nx x ny grid (GDAL's geotransform `gt`, no rotation) as GDAL's rasterizer burns
        /// them (centre rule or all touched): geometry g has the rings ring_offsets[geom_rings[g]] ..
        /// ring_offsets[geom_rings[g + 1]] (even-odd over them), ring r the points ring_offsets[r] ..
        /// ring_offsets[r + 1] of xy (x, y pairs).
        fn io_polygon_runs(
            xy: &[f64],
            ring_offsets: &[i64],
            geom_rings: &[i64],
            gt: &[f64],
            nx: i32,
            ny: i32,
            all_touched: bool,
        ) -> Result<RunsOut>;
        /// value[z] burnt into the cells of zone z of out (ny x nx), zone after zone (the later win), or added.
        fn io_burn_runs(out: &mut [f64], ny: i32, nx: i32, runs: &RunsOut, value: &[f64], add: bool) -> Result<()>;
        /// Statistics of every zone and band of values (bands, ny, nx; NaN no data): (zones, bands, stats); the
        /// statistics the library's (0 count, 1 nodata, 2 sum, 3 mean, 4 min, 5 max, 6 range, 7 std, 8 var, 9
        /// median, 10 majority, 11 minority, 12 unique, 13 percentile).
        fn io_zonal_stats(
            values: &[f64],
            bands: i32,
            ny: i32,
            nx: i32,
            runs: &RunsOut,
            stats: &[i32],
            percentiles: &[f64],
        ) -> Result<Vec<f64>>;
        /// exactextractr's exact_extract(fun = "sum"): the coverage-weighted sums of every layer (layers, ny, nx)
        /// over every feature (polygons: rings of xy points), features x layers. grid: xmin, ymin, xmax, ymax, dx,
        /// dy.
        #[allow(clippy::too_many_arguments)]
        fn io_exact_sums(
            values: &[f64],
            layers: i64,
            ny: i64,
            nx: i64,
            grid: &[f64],
            xy: &[f64],
            ring_offsets: &[i64],
            polygon_offsets: &[i64],
            feature_offsets: &[i64],
        ) -> Result<Vec<f64>>;
        /// Zonation's (Eigen AVX) sum of doubles, and of floats from an offset of the packets.
        fn prio_eigen_sum(values: &[f64]) -> f64;
        fn prio_eigen_sum_f32(values: &[f32], offset: i64) -> f32;
        fn opt_marxan(data: &MarxanData, options: &MarxanOptions) -> Result<MarxanOut>;
        /// ProxIRR's alpha of every entry (a feature in a unit): its local and global amounts and target.
        fn proxirr_alpha(local: &[f64], global: &[f64], target: &[f64], triage: bool) -> Result<Vec<f64>>;
        fn proxirr_beta_gamma(start: &[i64], alphas: &[f64]) -> Result<ProxirrOut>;
        fn opt_features(values: &[f64], layers: i64, unit: &[i64]) -> Result<FeaturesOut>;
        fn opt_solve(model: &MilpModel, settings: &SolveSettings, method: &str, n_units: i64) -> Result<SolveOut>;
        /// The library's cut engine (opt/cut.cpp) on a minimum set in Marxan's form (BLM 1): a Lagrangian bound
        /// by minimum cuts, repaired selections (`initial`: a selection to start from, or empty); the watch asked
        /// how to go on.
        #[allow(clippy::too_many_arguments)]
        fn opt_solve_cut(
            cost: &[f64],
            status: &[i32],
            offset: &[i64],
            spindex: &[i32],
            amount: &[f64],
            target: &[f64],
            nb_start: &[i64],
            nb: &[i32],
            nb_cost: &[f64],
            gap: f64,
            time_limit: f64,
            initial: &[i32],
            threads: i32,
            watch: &mut SolveWatch,
        ) -> Result<EngineOut>;
        /// The library's closure engine (opt/closure.cpp): penalties w z_i (1 - z_j), side rows on the units
        /// (`geq`: >=, else <=) by column; the watch asked how to go on.
        #[allow(clippy::too_many_arguments)]
        fn opt_solve_closure(
            cost: &[f64],
            fixed: &[i8],
            pen_i: &[i32],
            pen_j: &[i32],
            pen_w: &[f64],
            rhs: &[f64],
            geq: &[u8],
            col_start: &[i64],
            col_row: &[i32],
            col_val: &[f64],
            gap: f64,
            time_limit: f64,
            threads: i32,
            initial: &[u8],
            watch: &mut SolveWatch,
        ) -> Result<EngineOut>;
        /// The library's zones cut engine (opt/zones_cut.cpp): a minimum set with zones and pair terms w [x_a != x_b]
        /// over the unit-zone columns (z * n + i), the targets by column; `start`: a solution of the columns, or
        /// empty; the watch asked how to go on.
        #[allow(clippy::too_many_arguments)]
        fn opt_solve_zone_cut(
            n: i64,
            nz: i64,
            cost: &[f64],
            lb: &[f64],
            ub: &[f64],
            mandatory: bool,
            t_start: &[i64],
            t_index: &[i64],
            t_value: &[f64],
            target: &[f64],
            pi: &[i32],
            pj: &[i32],
            pw: &[f64],
            gap: f64,
            time_limit: f64,
            start: &[f64],
            watch: &mut SolveWatch,
        ) -> Result<EngineOut>;
        /// opt_solve, the watch told how it goes a few times a second (and stopping it: the status
        /// "cancelled").
        fn opt_solve_watched(
            model: &MilpModel,
            settings: &SolveSettings,
            method: &str,
            n_units: i64,
            watch: &mut SolveWatch,
        ) -> Result<SolveOut>;
        /// The library's solve_connected for corridors (prioritize/_milp_connect.py without patches): the root's node
        /// cuts by rounds on the linear relaxation (40 % of the time limit), then HiGHS's MIP on the model with them,
        /// the same cuts separated at its nodes too (presolve off), from `settings.start`; the watch as
        /// opt_solve_watched.
        fn opt_solve_corridors(
            model: &MilpModel,
            settings: &SolveSettings,
            nets: &[CorridorNet],
            watch: &mut SolveWatch,
        ) -> Result<SolveOut>;
        /// prioritizr's boundary of a solution (rcpp_boundary): the strictly lower triangle of the boundary
        /// matrix in compressed columns, every unit's exposed and total boundary.
        fn eval_boundary(
            edge_factor: f64,
            start: &[i64],
            index: &[i64],
            value: &[f64],
            exposed: &[f64],
            total: &[f64],
            solution: &[f64],
        ) -> Result<f64>;
        /// prioritizr's Ferrier scores (rcpp_ferrier_score) of the selected units: rij features x units in
        /// compressed columns; the scores as features x units in compressed columns.
        fn eval_ferrier(
            start: &[i64],
            index: &[i64],
            value: &[f64],
            nrow: i64,
            targets: &[f64],
            selected: &[u8],
        ) -> Result<CscOut>;
        /// Armadillo's accumulate (two interleaved partial sums).
        fn eval_accumulate(x: &[f64]) -> f64;
        /// prioritizr's connectivity of a solution (rcpp_connectivity, or rcpp_asym_connectivity with asym): the
        /// units' matrix in compressed columns.
        fn eval_connectivity(start: &[i64], index: &[i64], value: &[f64], solution: &[f64], asym: bool) -> Result<f64>;
        /// prioritizr's boundary of a solution with zones (rcpp_boundary): edge factors per zone, zones nz x nz
        /// (row-major), the solution zone after zone.
        #[allow(clippy::too_many_arguments)]
        fn eval_boundary_zones(
            edge_factor: &[f64],
            zones: &[f64],
            start: &[i64],
            index: &[i64],
            value: &[f64],
            exposed: &[f64],
            total: &[f64],
            solution: &[f64],
        ) -> Result<f64>;
        /// prioritizr's connectivity of a solution with zones (asym: the asymmetric one).
        fn eval_connectivity_zones(
            start: &[i64],
            index: &[i64],
            value: &[f64],
            zones: &[f64],
            solution: &[f64],
            asym: bool,
        ) -> Result<f64>;
        /// prioriactions's model (problem()'s matrices) bit for bit.
        fn actions_compile(input: &ActionsInput, settings: &ActionsSettings) -> Result<ActionsModel>;
        /// The model a general solver gets, as the library's: equivalent (curve 1: the benefit columns substituted,
        /// activation per action; empty, no rows or columns, when it does not apply), else prioriactions's with the
        /// activation rows per action and the response curves as pieces.
        fn actions_model(input: &ActionsInput, settings: &ActionsSettings, equivalent: bool) -> Result<ActionsModel>;
        /// Every pair's benefit for a solution (units, then actions).
        fn actions_local_benefit(input: &ActionsInput, x: &[f64]) -> Result<Vec<f64>>;
        /// A multi-action problem solved (the library's closure engine, then HiGHS): x the units, the actions, the
        /// pairs' benefits; start: units then actions (empty: none).
        fn actions_solve(
            input: &ActionsInput,
            settings: &ActionsSettings,
            gap: f64,
            time_limit: f64,
            start: &[f64],
        ) -> Result<SolveOut>;
        /// rcpp_stats_benefit: the most benefit (an empty solution) or a solution's (units, then actions).
        fn actions_benefit(input: &ActionsInput, solution: &[f64]) -> Result<ActionsBenefit>;
        /// (monitoring, every threat's actions' cost) of a solution.
        fn actions_costs(input: &ActionsInput, units: &[f64], actions: &[f64]) -> Result<Vec<f64>>;
        /// (units, every threat's actions' boundary) of a solution.
        fn actions_connectivity(input: &ActionsInput, units: &[f64], actions: &[f64]) -> Result<Vec<f64>>;
        /// Every (feature, unit) pair.
        fn actions_pairs(input: &ActionsInput) -> Result<ActionsPairs>;
        fn lsm_table(
            values: &[i32],
            na: &[u8],
            ny: i64,
            nx: i64,
            resx: f64,
            resy: f64,
            options: &LsmOptions,
            levels: &[i32],
            names: &[String],
            labels: bool,
        ) -> Result<LsmTable>;
        /// Landscape-level metrics in a moving window (wy x wx, odd sides, non-zero cells part of it): the maps
        /// of the metrics one after the other.
        fn lsm_window(
            values: &[i32],
            na: &[u8],
            ny: i64,
            nx: i64,
            resx: f64,
            resy: f64,
            window: &[u8],
            wy: i64,
            wx: i64,
            names: &[String],
            options: &LsmOptions,
        ) -> Result<Vec<f64>>;

        /// The cells (wy x wx) of polygon rings (sizes: points per ring, then their xs and ys) burnt as GDAL's
        /// rasterizer with ALL_TOUCHED=TRUE; gt: GDAL's geotransform of the grid.
        fn lsm_rasterize(sizes: &[i64], xs: &[f64], ys: &[f64], gt: &[f64], nx: i32, ny: i32) -> Result<Vec<u8>>;
        /// R's sin(x) and cos(x) (the x87 bits of R on x86-64 Windows): the sines, then the cosines.
        fn lsm_r_sincos(x: &[f64]) -> Vec<f64>;
        /// R's cor(x, method = "pearson" | "spearman" | "kendall") of the columns of the n x m column-major x: m x m.
        fn lsm_r_cor(x: &[f64], n: i64, m: i64, method: &str) -> Result<Vec<f64>>;

        fn allow_matrix(x: &[f64], hist: &[i64], classes: &[f64], cd: &[f64], rules: &[i64]) -> Result<Vec<f64>>;
        fn auto_convert(x: &[f64], prob: &[f64], classes: &[f64], mask: &[i64]) -> Result<Vec<f64>>;
        fn neighbourhood_allow(
            landscape: &[f64],
            ny: i64,
            nx: i64,
            classes: &[f64],
            rules: &[NbRule],
        ) -> Result<Vec<f64>>;

        fn clues(
            tprob: &[f64],
            landuse: &[f64],
            demand: &[f64],
            codes: &[f64],
            jitter: f64,
            scale: f64,
            max_iter: f64,
            max_diff: f64,
            mean_diff: f64,
            rng: Pin<&mut RRng>,
        ) -> Result<CluesOut>;
        fn ordered(
            tprob: &[f64],
            x: &[f64],
            demand: &[f64],
            classes: &[f64],
            order: &[f64],
            stochastic: bool,
            rng: Pin<&mut RRng>,
        ) -> Result<OrderedOut>;

        fn approx_extrap(x: &[f64], y: &[f64], xout: &[f64]) -> Result<Vec<f64>>;
        fn round_sum(x: &[f64], nrow: i64, ncol: i64, ncell: i64) -> Result<Vec<f64>>;
        fn markov_from_counts(counts: &[f64], k: i32, kept: &mut Vec<i32>) -> Result<Vec<f64>>;
        fn markov_root(p: &[f64], k: i32, n: i32) -> Result<Vec<f64>>;
        fn markov_project(areas: &[f64], p: &[f64], k: i32, steps: i32) -> Result<Vec<f64>>;

        fn woe_buckets(
            var: &[f64],
            categorical: bool,
            classes: &[f64],
            start: f64,
            inc: f64,
            n_buckets: i64,
        ) -> Result<Vec<i32>>;
        fn woe_counts(
            t0: &[f64],
            t1: &[f64],
            buckets: &[i32],
            n_buckets: i64,
            from: f64,
            final_classes: &[f64],
        ) -> Result<Vec<i64>>;
        fn woe_probability(
            landscape: &[f64],
            from: f64,
            buckets: &[i32],
            weights: &[f64],
            offsets: &[i64],
        ) -> Result<Vec<f64>>;
        fn woe_weights(nb: f64, b: f64, n: f64, a: f64, fix: bool) -> WoeWeights;
        fn woe_generalise(
            possible: &[i64],
            executed: &[i64],
            min_delta: f64,
            max_delta: f64,
            tolerance: f64,
            fix: bool,
        ) -> Result<Vec<i32>>;
        fn woe_normalise(sums: &mut [f64], k: i32, n: i64) -> Result<()>;

        fn glm_logit(x: &[f64], y: &[f64], n: i32, p: i32, maxit: i32, epsilon: f64) -> Result<GlmFit>;
        fn glm_predict(x: &[f64], n: i64, p: i32, fit: &GlmFit) -> Result<Vec<f64>>;

        fn allocate_patches(
            ny: i64,
            nx: i64,
            landscape: &[i32],
            specs: &[PatchSpec],
            prune_factor: f64,
            win_rows: i32,
            win_cols: i32,
            seed: u64,
        ) -> Result<PatchOut>;
        fn cars(
            ny: i64,
            nx: i64,
            k: i32,
            landscape: &[i32],
            fixed: &[u8],
            region: &[i32],
            nreg: i32,
            probability: &[f64],
            weights: &[f64],
            seeds: &[f64],
            allowed: &[u8],
            demand: &[i64],
            window: i32,
            decay: f64,
            step: f64,
            max_iter: i64,
            seed: u64,
        ) -> Result<CarsOut>;
        fn similarity(a: &[i32], b: &[i32], ny: i64, nx: i64, window: i32, exponential: bool) -> Result<SimilarityOut>;
        fn observed_patches(a: &[f64], b: &[f64], ny: i64, nx: i64, from: f64, to: f64) -> Result<ObservedPatches>;

        // simulate bridge (landschaft-bb)
        #[allow(clippy::too_many_arguments)]
        fn cost_accumulated(
            values: &[f64],
            ny: i64,
            nx: i64,
            xmin: f64,
            xmax: f64,
            ymin: f64,
            ymax: f64,
            wrap: bool,
            directions: i32,
            symmetric: bool,
            sources: &[i64],
        ) -> Result<Vec<f64>>;

        /// numpy's legacy RandomState seeded with an integer (MOLUSCE's numpy.random.seed).
        #[namespace = "sim"]
        type NumpyRandomState;
        fn numpy_rng_new(seed: u32) -> UniquePtr<NumpyRandomState>;
        fn numpy_rng_random_sample(rng: Pin<&mut NumpyRandomState>, n: usize) -> Vec<f64>;
        fn molusce_categories(values: &[f64], bounds: &[f64]) -> Result<Vec<f64>>;
        fn molusce_total(factors: &[f64], nf: i32, n: i64, weights: &[MolusceFactor]) -> Result<Vec<f64>>;
        fn molusce_prediction_woe(
            state: &[f64],
            classes: &[f64],
            codes: &[i64],
            totals: &[f64],
        ) -> Result<MolusceForecastOut>;
        fn molusce_prediction_classes(state: &[f64], layers: &[f64], classes: &[f64]) -> Result<MolusceForecastOut>;
        fn molusce_ca_step(
            state: &[f64],
            prediction: &[f64],
            confidence: &[f64],
            counts: &[MolusceChange],
            rng: Pin<&mut NumpyRandomState>,
        ) -> Result<MolusceStepOut>;
        #[allow(clippy::too_many_arguments)]
        fn clumondo_year(
            s: &ClumondoSettingsIn,
            oldco: &[i32],
            region: &[i32],
            age: &[i32],
            suit: &[f32],
            allow_maps: &[f32],
            demand: &[f64],
            dem_elas: &[f32],
        ) -> Result<ClumondoYearOut>;
        fn clumondo_logit(region: &[i32], x: &[f32], constant: f64, coef: &[f32]) -> Result<Vec<f32>>;
        fn clumondo_add_neighbourhood(
            suit: &[f32],
            ny: i64,
            nx: i64,
            oldco: &[i32],
            region: &[i32],
            parts: &[ClumondoNbIn],
        ) -> Result<Vec<f32>>;
        fn clumondo_add_preference(row: &[f32], region: &[i32], values: &[f32], weight: f32) -> Result<Vec<f32>>;
        fn clumondo_random_age(ncell: i64, max_age: i32, seed: u32) -> Result<Vec<i32>>;
        #[allow(clippy::too_many_arguments)]
        fn futures_run(
            s: &FuturesIn,
            climate: &FuturesClimateIn,
            developed: &[i32],
            region: &[i32],
            pot_region: &[i32],
            devpressure: &[f32],
            aggregated: &[f32],
            weight: &[f32],
            zone: &[i32],
        ) -> Result<FuturesOut>;

        // out-of-core landscapes (tiles)

        /// The library's out-of-core landscape: a raster labelled block by block of rows (a multiple of 64), the
        /// pieces of the patches joined across the seams; the same metrics as the map in memory.
        #[namespace = "lsm"]
        #[cxx_name = "TiledLandscape"]
        type LsmTiled;

        /// An out-of-core landscape of nx x ny cells and the map's classes (those of every block).
        fn lsm_tiled_new(
            nx: i64,
            ny: i64,
            resx: f64,
            resy: f64,
            options: &LsmOptions,
            class_values: &[i32],
        ) -> Result<UniquePtr<LsmTiled>>;
        /// The classes of a block (landscapemetrics' get_unique_values), increasing.
        fn lsm_unique_values(values: &[i32], na: &[u8]) -> Vec<i32>;
        /// The first pass: a block of `rows` rows from row `y0`, with `above` and `below` rows of context.
        fn lsm_tiled_add(
            t: Pin<&mut LsmTiled>,
            values: &[i32],
            na: &[u8],
            y0: i64,
            rows: i64,
            above: i64,
            below: i64,
        ) -> Result<()>;
        fn lsm_tiled_finish(t: Pin<&mut LsmTiled>) -> Result<()>;
        /// The rows of context the detail pass's blocks need (core areas, enn).
        fn lsm_tiled_detail_halo(t: &LsmTiled, core: bool, enn: bool) -> i64;
        fn lsm_tiled_begin_detail(
            t: Pin<&mut LsmTiled>,
            core: bool,
            gyrate: bool,
            circle: bool,
            enn: bool,
        ) -> Result<()>;
        /// The detail pass (core areas, gyrate, circle, enn): the blocks again, with their context.
        fn lsm_tiled_detail(
            t: Pin<&mut LsmTiled>,
            values: &[i32],
            na: &[u8],
            y0: i64,
            rows: i64,
            above: i64,
            below: i64,
        ) -> Result<()>;
        /// The end of the detail pass: whether gyrate with cell_center needs the pass of ties.
        fn lsm_tiled_end_detail(t: Pin<&mut LsmTiled>) -> Result<bool>;
        fn lsm_tiled_tie(
            t: Pin<&mut LsmTiled>,
            values: &[i32],
            na: &[u8],
            y0: i64,
            rows: i64,
            above: i64,
            below: i64,
        ) -> Result<()>;
        fn lsm_tiled_end_ties(t: Pin<&mut LsmTiled>) -> Result<()>;
        /// The metrics, as lsm_table (the patches' classes too).
        fn lsm_tiled_table(t: Pin<&mut LsmTiled>, levels: &[i32], names: &[String]) -> Result<LsmTable>;
        /// The patch of every cell of a block of the first pass (1.., 0 NA), read again without context.
        fn lsm_tiled_labels(t: &LsmTiled, values: &[i32], na: &[u8], y0: i64, rows: i64) -> Result<Vec<i32>>;
        /// The values of every band (bands x ny x nx, NaN no data) at points: (points x bands); NaN outside the
        /// grid or on no data; bilinear from the four cell centres around, the weights over those with data
        /// (the library's extract). The values are the rows [row0, row0 + ny) of a grid of ny_total rows (gt the
        /// grid's): the points in those rows (with one row around for bilinear) get the whole grid's values.
        /// Omniscape 0.7's moving-window circuits (the library's circuit::omniscape): resistance (NaN no data, > 0)
        /// and source strengths (ny x nx); the conditions' present and future values (empty: none), and per
        /// condition [equal (1) or within (0), lower, upper].
        #[allow(clippy::too_many_arguments)]
        fn circuit_omniscape(
            resistance: &[f64],
            source: &[f64],
            nx: i64,
            ny: i64,
            radius: i32,
            buffer: i32,
            block_size: i32,
            four_neighbors: bool,
            resistance_is_conductance: bool,
            correct_artifacts: bool,
            flow_potential: bool,
            condition1: &[f64],
            condition1_future: &[f64],
            condition2: &[f64],
            condition2_future: &[f64],
            comparisons: &[f64],
            memory_limit: f64,
        ) -> Result<OmniscapeOut>;
        /// Circuitscape's advanced mode on a raster (the library's circuit::advanced): conductance, source (amps)
        /// and ground (conductance to ground, +Inf direct), ny x nx.
        fn circuit_advanced(
            conductance: &[f64],
            source: &[f64],
            ground: &[f64],
            nx: i64,
            ny: i64,
            four_neighbors: bool,
        ) -> Result<CircuitOut>;
        /// Circuitscape's pairwise mode on a raster (the library's circuitscape_pairwise): the conductances, the
        /// short-circuit regions (empty: none), the focal points' cells, their ids when they make regions (empty:
        /// none), the pairs excluded (n x n), and [cum, max, focal_zero, null_currents, null_voltages,
        /// log_transform].
        #[allow(clippy::too_many_arguments)]
        fn circuit_pairwise(
            gmap: &[f64],
            polymap: &[i64],
            nx: i64,
            ny: i64,
            point_cells: &[i64],
            region_ids: &[i64],
            excluded: &[u8],
            avg_resistances: bool,
            four_neighbors: bool,
            flags: &[u8],
        ) -> Result<PairwiseOut>;
        /// Circuitscape's advanced mode on a raster (the library's circuitscape_advanced): sources and grounds by
        /// cell (grounds as conductances, +Inf direct), summed per node; policy 0 keepall, 1 rmvsrc, 2 rmvgnd, 3
        /// rmvall.
        #[allow(clippy::too_many_arguments)]
        fn circuit_cs_advanced(
            gmap: &[f64],
            polymap: &[i64],
            nx: i64,
            ny: i64,
            source: &[f64],
            ground: &[f64],
            avg_resistances: bool,
            four_neighbors: bool,
            policy: i32,
        ) -> Result<CsAdvancedOut>;
        /// Circuitscape's advanced mode on a network (0-based nodes 0..m-1; edges a, b of conductance w): sources
        /// and grounds by node (grounds as conductances, +Inf direct); policy 0 keepall, 1 rmvsrc, 2 rmvgnd, 3
        /// rmvall.
        #[allow(clippy::too_many_arguments)]
        fn circuit_network_advanced(
            a: &[i32],
            b: &[i32],
            w: &[f64],
            m: i32,
            source: &[f64],
            ground: &[f64],
            policy: i32,
        ) -> Result<NetworkOut>;
        /// Circuitscape's pairwise mode on a network: `points` the focal nodes (-1: not in the graph), `excluded`
        /// n x n pairs not solved; with `volt_maps`/`cur_maps` every pair's node values, with `cum` the summed
        /// currents.
        #[allow(clippy::too_many_arguments)]
        fn circuit_network_pairwise(
            a: &[i32],
            b: &[i32],
            w: &[f64],
            m: i32,
            points: &[i32],
            excluded: &[u8],
            volt_maps: bool,
            cur_maps: bool,
            cum: bool,
        ) -> Result<NetworkOut>;
        /// Advanced-mode solves of many problems on one raster graph (the library's circuitscape_multi_advanced):
        /// per problem its source and ground cells and values (offsets into the lists) and the cell whose
        /// component alone is solved (-1: every component); policy 0 keepall, 1 rmvsrc, 2 rmvgnd, 3 rmvall.
        #[allow(clippy::too_many_arguments)]
        fn circuit_multi_advanced(
            gmap: &[f64],
            polymap: &[i64],
            nx: i64,
            ny: i64,
            avg_resistances: bool,
            four_neighbors: bool,
            src_cells: &[i64],
            src_vals: &[f64],
            src_offsets: &[i64],
            gnd_cells: &[i64],
            gnd_vals: &[f64],
            gnd_offsets: &[i64],
            checks: &[i64],
            policy: i32,
        ) -> Result<MultiOut>;
        /// Surface metrics of a raster (the library's surface module, geodiv's numbers): the metrics `ids` (in the
        /// order of surf::WindowMetric: sa, sq, ssk, sku, sv, sph, smean, sdq, sdq6, sdr, sds, ssc, s10z, sbi, sci,
        /// svi, sk, spk, svk, sal, str, std, stdi, srw, srwi, shw, sfd) of the values (ny x nx, NaN NA) on an
        /// extent [xmin, xmax, ymin, ymax], as the library's surface.metrics computes them.
        fn surf_metrics(z: &[f64], nx: i32, ny: i32, extent: &[f64], lonlat: bool, ids: &[i32]) -> Result<Vec<f64>>;
        /// The metrics `ids` in a size x size window around every cell (a map each, concatenated).
        #[allow(clippy::too_many_arguments)]
        fn surf_window(
            z: &[f64],
            nx: i32,
            ny: i32,
            extent: &[f64],
            lonlat: bool,
            size: i32,
            circle: bool,
            ids: &[i32],
        ) -> Result<Vec<f64>>;
        /// Slope or aspect as terra::terrain (radians or degrees; Horn's 8 or 4 neighbours).
        #[allow(clippy::too_many_arguments)]
        fn surf_terrain(
            z: &[f64],
            nx: i32,
            ny: i32,
            extent: &[f64],
            lonlat: bool,
            neighbors: i32,
            degrees: bool,
            aspect: bool,
        ) -> Result<Vec<f64>>;
        /// A statistic (0 mean, 1 sum, 2 min, 3 max, 4 sd) of a wr x wc window mask around every cell.
        #[allow(clippy::too_many_arguments)]
        fn surf_focal(
            z: &[f64],
            nx: i32,
            ny: i32,
            extent: &[f64],
            wr: i32,
            wc: i32,
            mask: &[u8],
            stat: i32,
        ) -> Result<Vec<f64>>;
        /// spatialEco's tri.
        fn surf_tri(z: &[f64], nx: i32, ny: i32, extent: &[f64], wr: i32, wc: i32) -> Result<Vec<f64>>;
        /// spatialEco's curvature (0 planform, 1 profile, 2 total, 3 mcnab, 4 bolstad).
        fn surf_curvature(z: &[f64], nx: i32, ny: i32, extent: &[f64], kind: i32) -> Result<Vec<f64>>;
        /// spatialEco's tpi over a window mask.
        #[allow(clippy::too_many_arguments)]
        fn surf_tpi(
            z: &[f64],
            nx: i32,
            ny: i32,
            extent: &[f64],
            wr: i32,
            wc: i32,
            mask: &[u8],
            normalize: bool,
        ) -> Result<Vec<f64>>;
        /// spatialEco's hsp over the scales' window masks (concatenated).
        #[allow(clippy::too_many_arguments)]
        fn surf_hsp(
            z: &[f64],
            nx: i32,
            ny: i32,
            extent: &[f64],
            rows: &[i32],
            cols: &[i32],
            masks: &[u8],
            normalize: bool,
        ) -> Result<Vec<f64>>;
        /// geodiv's fitplane of an order (0-6): the surface, and spatial's failure code.
        fn surf_fit_plane(z: &[f64], nx: i32, ny: i32, extent: &[f64], order: i32) -> Result<PlaneOut>;
        /// geodiv's bestfitplane: the surface of order 0-3 of the smallest residuals, and its order.
        fn surf_best_fit_plane(z: &[f64], nx: i32, ny: i32, extent: &[f64]) -> Result<PlaneOut>;
        /// geodiv's findpeaks (or the valleys): their cells, row order.
        fn surf_peaks(z: &[f64], nx: i32, ny: i32, extent: &[f64], valleys: bool) -> Result<Vec<i64>>;
        /// The bearing area curve, and the heights at the bearings `probs`.
        fn surf_bearing(z: &[f64], probs: &[f64]) -> Result<BearingOut>;
        /// geodiv's aacf image.
        fn surf_aacf(z: &[f64], nx: i32, ny: i32, extent: &[f64], lonlat: bool) -> Result<AacfOut>;
        /// The directions of a transition layout (gdistance's): (row, column) offsets, pairs.
        fn cost_offsets(directions: i32, symmetric: bool) -> Result<Vec<i32>>;
        /// Transition values of a built-in function of the two cells' values (gdistance's transition()): mean,
        /// min, max, sum, prod, from, to, diff, harmonic, geometric; `grid` [ny, nx, xmin, xmax, ymin, ymax,
        /// wrap].
        fn cost_builtin(x: &[f64], grid: &[f64], directions: i32, symmetric: bool, function: &str) -> Result<Vec<f64>>;
        /// gdistance's geoCorrection on transition values (type 'c' or 'r').
        #[allow(clippy::too_many_arguments)]
        fn cost_geo_correction(
            values: &[f64],
            grid: &[f64],
            directions: i32,
            symmetric: bool,
            lonlat: bool,
            kind: &str,
            resistance: bool,
            scale: bool,
            factors: bool,
        ) -> Result<Vec<f64>>;
        /// Least costs between cells (gdistance's costDistance): from x to, row-major.
        fn cost_matrix(
            values: &[f64],
            grid: &[f64],
            directions: i32,
            symmetric: bool,
            from: &[i64],
            to: &[i64],
        ) -> Result<Vec<f64>>;
        /// The neighbour cell of every (direction, cell) of a transition layout (-1: none).
        fn cost_neighbours(grid: &[f64], directions: i32, symmetric: bool) -> Result<Vec<i64>>;
        /// Row (0) or column (1) sums of a transition matrix as the Matrix package's, or counts of the
        /// connections.
        fn cost_margin_sums(
            values: &[f64],
            grid: &[f64],
            directions: i32,
            symmetric: bool,
            margin: i32,
            count: bool,
        ) -> Result<Vec<f64>>;
        /// R's sqrt, exp, log or x^y (mingw's x87 maths) of every value.
        fn cost_rmath(name: &str, x: &[f64], y: f64) -> Result<Vec<f64>>;
        /// Effective resistances between cells (gdistance's commuteDistance, before the volume).
        fn cost_commute(
            values: &[f64],
            grid: &[f64],
            directions: i32,
            symmetric: bool,
            cells: &[i64],
        ) -> Result<CommuteOut>;
        /// Net passages of a random walk (gdistance's passage without theta); `quirk`: gdistance's potential
        /// of the grounded cell.
        #[allow(clippy::too_many_arguments)]
        fn cost_rw_passages(
            values: &[f64],
            grid: &[f64],
            directions: i32,
            symmetric: bool,
            origins: &[i64],
            goals: &[i64],
            quirk: bool,
        ) -> Result<Vec<f64>>;
        /// Randomised-shortest-path passages (gdistance's passage with theta): per cell, or per connection.
        #[allow(clippy::too_many_arguments)]
        fn cost_rsp_passages(
            values: &[f64],
            grid: &[f64],
            directions: i32,
            symmetric: bool,
            origins: &[i64],
            goals: &[i64],
            theta: f64,
            net: bool,
            edges: bool,
        ) -> Result<Vec<f64>>;
        /// Randomised-shortest-path distances (gdistance's rSPDistance): from x to, row-major.
        #[allow(clippy::too_many_arguments)]
        fn cost_rsp_distances(
            values: &[f64],
            grid: &[f64],
            directions: i32,
            symmetric: bool,
            from: &[i64],
            to: &[i64],
            theta: f64,
            net: bool,
            method: i32,
        ) -> Result<Vec<f64>>;
        /// The connections (from, to, value) of the graph of cells with outgoing connections, in flow order
        /// (pathInc's).
        fn cost_graph_edges(values: &[f64], grid: &[f64], directions: i32, symmetric: bool) -> Result<EdgesOut>;
        /// The flows on every connection from the origin to each location (pathInc): a random walk (theta NaN;
        /// `quirk` gdistance's grounded cell) or randomised shortest paths; locations x connections.
        #[allow(clippy::too_many_arguments)]
        fn cost_path_flows(
            values: &[f64],
            grid: &[f64],
            directions: i32,
            symmetric: bool,
            origin: i64,
            locs: &[i64],
            theta: f64,
            quirk: bool,
        ) -> Result<Vec<f64>>;
        /// pathInc's sums of overlap (0) / nonoverlap (1) of flows (na x ne, nb x ne) weighted per connection
        /// (nr x ne): functions x nr x na x nb, NaN where `upper` leaves the lower triangle out.
        #[allow(clippy::too_many_arguments)]
        fn cost_path_overlap(
            fa: &[f64],
            na: i64,
            fb: &[f64],
            nb: i64,
            ne: i64,
            r: &[f64],
            nr: i64,
            functions: &[i32],
            upper: bool,
        ) -> Result<Vec<f64>>;
        /// R's cov() of a complete matrix (n observations x k variables, row-major), in long double.
        fn cost_r_cov(x: &[f64], n: i64, k: i64) -> Result<Vec<f64>>;
        /// R's mean() (long double, two passes).
        fn cost_r_mean(x: &[f64]) -> f64;
        /// Neighbour lists of the processing groups under a compiled spatial condition (Biodiverse's).
        fn bio_find_neighbours(
            groups: &BioGroups,
            program: &BioProgram,
            procs: &[i32],
            parallel: bool,
        ) -> Result<BioCsr>;
        /// The groups passing a compiled definition query.
        fn bio_definition_query(groups: &BioGroups, program: &BioProgram, parallel: bool) -> Result<Vec<u8>>;
        /// Rotated, scaled x coordinates of the groups (Biodiverse's sidedness conditions).
        fn bio_side_rotation(coords: &[f64], ndim: i32, axis0: i32, axis1: i32, angle: f64) -> Result<Vec<f64>>;
        /// The calculations of the index engine.
        fn bio_calculations() -> Vec<BioCalcInfo>;
        /// Biodiverse's indices of the processing groups over their neighbour sets (set 2 when `two`; the tree
        /// when `with_tree`).
        #[allow(clippy::too_many_arguments)]
        fn bio_run_indices(
            view: &BioView,
            procs: &[i32],
            set1: &BioCsr,
            two: bool,
            set2: &BioCsr,
            calcs: &Vec<String>,
            parallel: bool,
            with_tree: bool,
            tree: &BioTree,
        ) -> Result<BioIndexOut>;
        /// Biodiverse's random generator (Math::Random::MT::Auto, the 64-bit Mersenne Twister).
        type BioRng;
        /// The spatial allocation state of rand_structured (caches kept across iterations), or none.
        type BioAlloc;
        fn bio_rng_new(seed: u64) -> UniquePtr<BioRng>;
        /// A shuffle of 0..n-1 (the permutation Math::Random::MT::Auto's shuffle applies to n items).
        fn bio_rng_shuffle(rng: Pin<&mut BioRng>, n: i64) -> Vec<i64>;
        fn bio_alloc_none() -> UniquePtr<BioAlloc>;
        /// The allocation state: `nbrs` the stored neighbour lists of each group and set (rows group * n_sets +
        /// set), `coords` the group names as numbers (n_groups x ndim), `seeds` the groups passing the seed
        /// condition.
        #[allow(clippy::too_many_arguments)]
        fn bio_alloc_new(
            order: &str,
            backtracking: &str,
            reseed_prob: f64,
            n_groups: i64,
            n_sets: i32,
            nbr_ptr: &[i64],
            nbr_idx: &[i32],
            same: bool,
            coords: &[f64],
            ndim: i32,
            have_seeds: bool,
            seeds: &[i32],
        ) -> Result<UniquePtr<BioAlloc>>;
        /// Biodiverse's rand_structured on a groups x labels CSR (the generator advances).
        #[allow(clippy::too_many_arguments)]
        fn bio_rand_structured(
            indptr: &[i64],
            indices: &[i32],
            counts: &[f64],
            n_groups: i64,
            n_labels: i64,
            rng: Pin<&mut BioRng>,
            multiplier: f64,
            addition: f64,
            alloc: Pin<&mut BioAlloc>,
        ) -> Result<BioCounts>;
        /// Biodiverse's swap randomisations (independent_swaps, independent_swaps_modified, curveball).
        #[allow(clippy::too_many_arguments)]
        fn bio_rand_swaps(
            indptr: &[i64],
            indices: &[i32],
            counts: &[f64],
            n_groups: i64,
            n_labels: i64,
            rng: Pin<&mut BioRng>,
            label_range: &[f64],
            kind: &str,
            swap_count: i64,
            max_swap_attempts: i64,
            stop_on_all_swapped: bool,
            use_max_swap: bool,
        ) -> Result<BioCounts>;
        /// Biodiverse's agglomerative clustering (the matrix and the joins): `nbrs` per condition each element's
        /// neighbours (rows set * n + element), `labels` per element its labels (direct indices), `pair_keys` e1 *
        /// n + e2 with their values otherwise; `recalc` gives link_recalculate's values when `use_recalc`.
        #[allow(clippy::too_many_arguments)]
        fn bio_cluster(
            names: &Vec<String>,
            n_sets: i32,
            nbr_ptr: &[i64],
            nbr_idx: &[i32],
            trim_processed: bool,
            direct: &str,
            label_ptr: &[i64],
            label_idx: &[i32],
            pair_keys: &[i64],
            pair_values: &[f64],
            linkage: &str,
            can_lump_zeroes: bool,
            min_poss: f64,
            have_tie_breaker: bool,
            breaker_keys: &Vec<String>,
            breaker_minmax: &Vec<String>,
            objective_max: bool,
            max_poss: f64,
            rng: Pin<&mut BioRng>,
            use_recalc: bool,
            recalc: &mut ClusterRecalc,
        ) -> Result<BioClusterOut>;
        /// Perl's sqrt (mingw's x87) of each value.
        fn bio_perl_sqrt(x: &[f64]) -> Vec<f64>;
        /// Biodiverse's is_ultrametric of a tree, and whether a node has more than two children.
        fn bio_ultrametric(tree: &BioTree) -> Result<Vec<u8>>;
        /// The cells of the least-cost paths from origin to each goal (igraph's ties).
        fn cost_paths(
            values: &[f64],
            grid: &[f64],
            directions: i32,
            symmetric: bool,
            origin: i64,
            goals: &[i64],
        ) -> Result<PathsOut>;
        #[allow(clippy::too_many_arguments)]
        fn io_extract(
            values: &[f64],
            bands: i32,
            ny: i32,
            nx: i32,
            gt: &[f64],
            x: &[f64],
            y: &[f64],
            bilinear: bool,
            row0: i32,
            ny_total: i32,
        ) -> Result<Vec<f64>>;

        /// Priority-Flood depression filling (NaN = missing); epsilon: Priority-Flood+epsilon.
        fn hydro_fill(z: &[f64], ny: i32, nx: i32, epsilon: bool) -> Result<Vec<f64>>;
        /// Least-cost depression breaching (WhiteboxTools' BreachDepressionsLeastCost).
        #[allow(clippy::too_many_arguments)]
        fn hydro_breach(
            z: &[f64],
            ny: i32,
            nx: i32,
            dx: f64,
            dy: f64,
            max_length: i32,
            max_cost: f64,
            min_dist: bool,
            small_num: f64,
            fill_rest: bool,
        ) -> Result<Vec<f64>>;
        /// D8 directions: 0 NE, 1 E, ... 7 N; -1 no flow; -2 missing.
        fn hydro_d8(
            z: &[f64],
            ny: i32,
            nx: i32,
            dx: f64,
            dy: f64,
            resolve_flats: bool,
            threads: i32,
        ) -> Result<Vec<i8>>;
        /// The D8 directions of the flat cells (Barnes et al. 2014), -1 elsewhere.
        fn hydro_flat_directions(z: &[f64], dir: &[i8], ny: i32, nx: i32, dx: f64, dy: f64) -> Result<Vec<i8>>;
        /// D8 flow accumulation (weights empty: 1 per cell).
        fn hydro_d8_accumulation(dir: &[i8], weight: &[f64], ny: i32, nx: i32) -> Result<Vec<f64>>;
        /// D-infinity azimuths (degrees clockwise from north; -1 no flow; NaN missing).
        fn hydro_dinf(z: &[f64], ny: i32, nx: i32, dx: f64, dy: f64, flats: &[i8], threads: i32) -> Result<Vec<f64>>;
        /// D-infinity flow accumulation.
        fn hydro_dinf_accumulation(angle: &[f64], weight: &[f64], ny: i32, nx: i32) -> Result<Vec<f64>>;
        /// Multiple flow direction accumulation (FD8, or Quinn's).
        #[allow(clippy::too_many_arguments)]
        fn hydro_mfd_accumulation(
            z: &[f64],
            ny: i32,
            nx: i32,
            dx: f64,
            dy: f64,
            exponent: f64,
            quinn: bool,
            flats: &[i8],
            weight: &[f64],
        ) -> Result<Vec<f64>>;
        /// pygeoprocessing's multiple flow directions (eight packed 4-bit weights).
        fn hydro_mfd_directions(z: &[f64], ny: i32, nx: i32, block: i32) -> Result<Vec<i32>>;
        /// pygeoprocessing's multiple flow accumulation.
        fn hydro_mfd_packed_accumulation(dir: &[i32], weight: &[f64], ny: i32, nx: i32) -> Result<Vec<f64>>;
        /// pygeoprocessing's distance to channel along the multiple flow directions.
        fn hydro_mfd_distance_to_channel(
            dir: &[i32],
            channel: &[u8],
            weight: &[f64],
            ny: i32,
            nx: i32,
        ) -> Result<Vec<f64>>;
        /// pygeoprocessing's stream extraction from the MFD accumulation (1 stream, 0 not, 255 missing).
        #[allow(clippy::too_many_arguments)]
        fn hydro_mfd_streams(
            acc: &[f64],
            dir: &[i32],
            ny: i32,
            nx: i32,
            threshold: f64,
            trace: f64,
            block: i32,
        ) -> Result<Vec<u8>>;
        /// pygeoprocessing's D8 (0 E ... 7 SE, 128 missing).
        fn hydro_pgp_d8(z: &[f64], ny: i32, nx: i32, block: i32) -> Result<Vec<u8>>;
        /// pygeoprocessing's D8 accumulation.
        fn hydro_pgp_d8_accumulation(dir: &[u8], weight: &[f64], ny: i32, nx: i32) -> Result<Vec<f64>>;
        /// pygeoprocessing's D8 distance to channel.
        fn hydro_pgp_d8_distance_to_channel(
            dir: &[u8],
            channel: &[u8],
            weight: &[f64],
            ny: i32,
            nx: i32,
        ) -> Result<Vec<f64>>;
        /// Height above the nearest drainage along the D8 directions.
        fn hydro_hand(z: &[f64], dir: &[i8], streams: &[u8], ny: i32, nx: i32) -> Result<Vec<f64>>;
        /// The links of a stream network along D8 directions (breaks empty: none).
        fn hydro_stream_links(dir: &[i8], stream: &[u8], breaks: &[u8], ny: i32, nx: i32) -> Result<HydroLinks>;
        /// The seed each cell drains to along the D8 directions (0: none).
        fn hydro_watersheds(dir: &[i8], seeds: &[i32], ny: i32, nx: i32) -> Result<Vec<i32>>;
        /// The length of the D8 path from each cell to the first target cell (NaN: none reached).
        fn hydro_flow_distance(dir: &[i8], targets: &[u8], ny: i32, nx: i32, dx: f64, dy: f64) -> Result<Vec<f64>>;

        /// The class index of every cell (-1 missing, -2 a code not in `codes`) and the first of unknown code.
        fn serv_classify(lulc: &[i64], valid: &[u8], codes: &[i64], threads: i32) -> Result<ServClasses>;
        /// InVEST's carbon pools (k x 4) by cell: above, below, soil, dead and total, one after the other.
        fn serv_carbon_pools(cls: &[i32], pools: &[f32], threads: i32) -> Result<Vec<f32>>;
        /// The sum of the non-NaN values in float64, in a fixed order.
        fn serv_total(x: &[f32], threads: i32) -> f64;
        /// pygeoprocessing's Euclidean distance transform (float32, pixels) to the non-zero cells.
        fn serv_distance_transform(region: &[u8], ny: i32, nx: i32, threads: i32) -> Result<Vec<f32>>;
        /// One threat's degradation by cell, added to `total` (given, access: empty for none).
        #[allow(clippy::too_many_arguments)]
        fn serv_threat_degradation(
            dist: &[f32],
            given: &[f32],
            cls: &[i32],
            sens: &[f32],
            access: &[f32],
            max_px: f64,
            exponential: bool,
            weight: f64,
            total: &mut [f32],
            threads: i32,
        ) -> Result<Vec<f32>>;
        /// Habitat quality h (1 - d^2.5 / (d^2.5 + k^2.5)) by cell.
        fn serv_quality(total: &[f32], cls: &[i32], habitat: &[f32], ksq: f64, threads: i32) -> Result<Vec<f32>>;
        /// InVEST's fractp (AET / P), computed in float64 if wide else float32.
        #[allow(clippy::too_many_arguments)]
        fn serv_water_fraction(
            cls: &[i32],
            kc: &[f32],
            root: &[f32],
            veg: &[f32],
            eto: &[f64],
            precip: &[f64],
            soil: &[f64],
            pawc: &[f64],
            z: f64,
            wide: bool,
            threads: i32,
        ) -> Result<Vec<f32>>;
        /// Water yield and actual evapotranspiration, one after the other.
        fn serv_water_yield(fractp: &[f32], precip: &[f64], wide: bool, threads: i32) -> Result<Vec<f64>>;
        /// Potential evapotranspiration eto * kc.
        fn serv_potential_et(cls: &[i32], kc: &[f32], eto: &[f64], wide: bool, threads: i32) -> Result<Vec<f64>>;
        /// pygeoprocessing's percent slope (float32, NaN missing).
        fn serv_pgp_slope(z: &[f64], ny: i32, nx: i32, xcell: f64, ycell: f64, threads: i32) -> Result<Vec<f32>>;
        /// InVEST's sediment deposition and flux, one after the other (MFD directions, or D8 when mfd is empty).
        #[allow(clippy::too_many_arguments)]
        fn serv_sediment_deposition(
            mfd: &[i32],
            d8: &[u8],
            e_prime: &[f32],
            sdr: &[f32],
            ny: i32,
            nx: i32,
            block: i32,
        ) -> Result<Vec<f32>>;
        // services bridge (landschaft-d1): nutrient delivery, pollination, seasonal water yield
        /// InVEST's effective retention of a nutrient down to the streams (MFD directions, or D8 when mfd is
        /// empty): float32, NaN where not reached.
        #[allow(clippy::too_many_arguments)]
        fn serv_ndr_retention(
            mfd: &[i32],
            d8: &[u8],
            stream: &[u8],
            eff: &[f32],
            crit: &[f32],
            ny: i32,
            nx: i32,
            cell_size: f64,
            block: i32,
        ) -> Result<Vec<f32>>;
        /// pygeoprocessing's normalized exponential decay kernel (a float32 square), distances in pixels.
        fn serv_poll_kernel(alpha: f64, max_distance: f64) -> Result<Vec<f32>>;
        /// pygeoprocessing's convolve_2d (ignoring nodata and edges, nodata masked): float64, NaN missing.
        fn serv_poll_convolve(signal: &[f32], ny: i64, nx: i64, kernel: &[f32], threads: i32) -> Result<Vec<f64>>;
        /// A species' habitat nesting, local foraging effectiveness and foraged flowers by season, one after the
        /// other (the substrates' and seasons' maps one after the other).
        fn serv_poll_local(
            nesting: &[f32],
            ns: &[f64],
            floral: &[f32],
            fa: &[f64],
            n: i64,
            threads: i32,
        ) -> Result<Vec<f32>>;
        /// Pollinator supply sa HN FR (float32).
        fn serv_poll_supply(hn: &[f32], fr: &[f64], sa: f64, threads: i32) -> Result<Vec<f32>>;
        /// Pollinator abundance FF / FR conv(PS), added to `total` (float32).
        fn serv_poll_abundance(
            ff: &[f32],
            fr: &[f64],
            cps: &[f64],
            total: &mut [f32],
            threads: i32,
        ) -> Result<Vec<f32>>;
        /// On-farm pollinator abundance of a season, added to `total` (float32).
        fn serv_poll_farm(half_sat: &[f32], abundance: &[f32], total: &mut [f32], threads: i32) -> Result<Vec<f32>>;
        /// Total and wild pollinator yield, one after the other (float32).
        fn serv_poll_yield(managed: &[f32], farm: &[f32], threads: i32) -> Result<Vec<f32>>;
        /// InVEST's local recharge: L, L_avail, L_sum_avail, AET and P one after the other (float64, NaN where not
        /// reached); the twelve months month-major, the precipitation and ET0 in float32 or float64 (the other
        /// empty).
        #[allow(clippy::too_many_arguments)]
        fn serv_swy_local_recharge(
            mfd: &[i32],
            d8: &[u8],
            ny: i32,
            nx: i32,
            block: i32,
            precip32: &[f32],
            precip64: &[f64],
            et032: &[f32],
            et064: &[f64],
            quickflow: &[f32],
            kc: &[f32],
            alpha: &[f32],
            beta: f32,
            gamma: f32,
        ) -> Result<Vec<f64>>;
        /// InVEST's baseflow: B and B_sum one after the other (float64, NaN where not reached).
        #[allow(clippy::too_many_arguments)]
        fn serv_swy_baseflow(
            mfd: &[i32],
            d8: &[u8],
            ny: i32,
            nx: i32,
            block: i32,
            l: &[f64],
            l_avail: &[f64],
            l_sum: &[f64],
            stream: &[u8],
        ) -> Result<Vec<f64>>;
        // end services bridge (landschaft-d1)

        /// What each buyer needs taken from the sellers' offers over the pairs (CSR by buyer: start, seller, cost):
        /// the most in all, then the least amount times cost; the amount of each pair.
        fn opt_transport(need: &[f64], offer: &[f64], start: &[i64], seller: &[i32], cost: &[f64]) -> Result<Vec<f64>>;

        // services bridge: coastal vulnerability
        /// The fetch rays from the shore points against the coastline's segments (x0, y0, x1, y1): the lengths
        /// (points x directions), then their ends (x, y), one block after the other.
        fn serv_coastal_rays(
            points: &[f64],
            on_land: &[u8],
            deltas: &[f64],
            max_fetch: f64,
            segments: &[f64],
            threads: i32,
        ) -> Result<Vec<f64>>;
        /// InVEST's mean bathymetry along each ray, over a float32 or a float64 raster (the other empty): -1, or
        /// the first ray off the raster, or -2 - ray when the raster has no value at all.
        #[allow(clippy::too_many_arguments)]
        fn serv_coastal_ray_depth(
            starts: &[f64],
            ends: &[f64],
            raster32: &[f32],
            raster64: &[f64],
            ny: i64,
            nx: i64,
            gt: &[f64],
            has_nodata: bool,
            nodata: f64,
            depth: &mut [f64],
            threads: i32,
        ) -> Result<i64>;
        /// The sum, count and whether any is not 0 of the valid cells within the kernel of each point (count -1
        /// where the window is off the raster), over a float32 or a float64 raster (the other empty).
        #[allow(clippy::too_many_arguments)]
        fn serv_coastal_aggregate(
            points: &[f64],
            raster32: &[f32],
            raster64: &[f64],
            ny: i64,
            nx: i64,
            gt: &[f64],
            has_nodata: bool,
            nodata: f64,
            exact_nodata: bool,
            kernel: &[u8],
            ksize: i64,
            pixel_dist: i64,
            sum: &mut [f64],
            count: &mut [i64],
            nonzero: &mut [u8],
            threads: i32,
        ) -> Result<()>;
        // end services bridge: coastal vulnerability

        /// Geomorphons (GRASS's r.geomorphon).
        #[allow(clippy::too_many_arguments)]
        fn surf_geomorphons(
            z: &[f32],
            ny: i32,
            nx: i32,
            north: f64,
            west: f64,
            ns_res: f64,
            ew_res: f64,
            search_cells: i32,
            skip_cells: i32,
            search_distance: f64,
            flat_threshold: f64,
            flat_distance: f64,
            flat_height: f64,
            max_resolution: f64,
            extended: bool,
            comparison: i32,
            outputs: u32,
        ) -> Result<GeomorphonsOut>;
        /// Hilltops (APP de topo de morro, Lei 12.651/2012); plain empty for none.
        #[allow(clippy::too_many_arguments)]
        fn surf_hilltops(
            z: &[f64],
            slope: &[f64],
            plain: &[u8],
            ny: i32,
            nx: i32,
            dx: f64,
            dy: f64,
            min_height: f64,
            min_slope: f64,
            line_slope: bool,
            fraction: f64,
        ) -> Result<HilltopsOut>;
        /// Gravitational interaction potential: the sum of m / d^beta over the source cells (mask empty: none).
        #[allow(clippy::too_many_arguments)]
        fn surf_gravity(
            mass: &[f64],
            mask: &[f64],
            ny: i32,
            nx: i32,
            beta: f64,
            dx: f64,
            dy: f64,
            self_distance: f64,
        ) -> Result<Vec<f64>>;
        /// The gravitational potential as a convolution of the masses (no value: 0) with the weight table, by R's
        /// FFT.
        fn surf_gravity_fft(mass: &[f64], weights: &[f64], ny: i32, nx: i32) -> Result<Vec<f64>>;
        /// The 1 / d^beta table by offset (|di|, |dj|).
        fn surf_gravity_weights(ny: i32, nx: i32, beta: f64, dx: f64, dy: f64, self_distance: f64) -> Result<Vec<f64>>;

        /// The Patcher of a continuous state (Dinamica EGO's PatcherContinuousState).
        #[allow(clippy::too_many_arguments)]
        fn sim_continuous_patches(
            stock: &[f64],
            probability: &[f64],
            ny: i64,
            nx: i64,
            quota: f64,
            mean: f64,
            variance: f64,
            isometry: f64,
            prune_factor: f64,
            win_rows: i32,
            win_cols: i32,
            seed: u64,
        ) -> Result<ContinuousOut>;
        /// Dinamica EGO's CalcCostMap: the cost from the nearest source and the directions to the predecessors.
        fn sim_friction_cost(
            source: &[u8],
            friction: &[f64],
            ny: i64,
            nx: i64,
            diagonal: f64,
            directions: bool,
        ) -> Result<FrictionOut>;
        /// Dinamica EGO's CalcDestinationMap: destinations drawn by attraction in quadrants (cells, in draw order).
        #[allow(clippy::too_many_arguments)]
        fn sim_destinations(
            attraction: &[f64],
            ny: i64,
            nx: i64,
            horizontal: i32,
            vertical: i32,
            per_quadrant: i32,
            min_distance: f64,
            max_attempts: i32,
            dx: f64,
            dy: f64,
            seed: u64,
        ) -> Result<Vec<i64>>;
        /// Run a SWAT+ project (its files: names, their bytes one after the other, the offsets of each).
        fn swat_run(names: &Vec<String>, data: &[u8], offsets: &[i64], c_factor_plant: bool) -> Result<SwatOut>;
        /// Dinamica EGO's CalcPathwayMap: the new path cells (cost or dir empty).
        #[allow(clippy::too_many_arguments)]
        fn sim_pathways(
            network: &[u8],
            sources: &[u8],
            cost: &[f64],
            dir: &[u8],
            ny: i64,
            nx: i64,
            lottery: bool,
            seed: u64,
        ) -> Result<Vec<u8>>;

        // movement ecology (the library's tf.move): move2's and amt's steps of tracks
        /// move2's mt_distance: to the next location of the same track (s2's sphere in lon / lat; NaN last).
        fn move_distances(x: &[f64], y: &[f64], track: &[i64], lonlat: bool, threads: i32) -> Result<Vec<f64>>;
        /// move2's mt_azimuth (radians): lwgeom's geodesic azimuth on the spheroid (a, 1 / f), atan2(dx, dy) else.
        fn move_azimuths(
            x: &[f64],
            y: &[f64],
            track: &[i64],
            lonlat: bool,
            a: f64,
            inv_flattening: f64,
            threads: i32,
        ) -> Result<Vec<f64>>;
        /// move2's mt_turnangle from mt_azimuth's values.
        fn move_turn_angles(azimuth: &[f64], threads: i32) -> Vec<f64>;
        /// Points at a fraction of steps: s2's interpolation in lon / lat, sf's st_line_sample otherwise.
        fn move_interpolate(
            x0: &[f64],
            y0: &[f64],
            x1: &[f64],
            y1: &[f64],
            fraction: &[f64],
            lonlat: bool,
        ) -> Result<MovePoints>;
        /// s2's centroid of points (degrees): [lon, lat].
        fn move_s2_centroid(lon: &[f64], lat: &[f64]) -> Result<Vec<f64>>;
        /// mt_sim_brownian_motion of one track drawn from R's generator (sigma: one or one per step).
        fn move_brownian(rng: Pin<&mut RRng>, t: &[f64], sigma: &[f64], x0: f64, y0: f64) -> Result<MovePoints>;
        /// amt's steps of groups (tracks or bursts): length, direction and turn angle (NaN at each group's last).
        fn move_amt_steps(x: &[f64], y: &[f64], group: &[i64], lonlat: bool) -> Result<MoveAmtSteps>;
        fn move_amt_tac(ta: &[f64]) -> f64;
        fn move_amt_sinuosity(sl: &[f64], ta: &[f64]) -> Result<f64>;
        fn move_amt_msd(x: &[f64], y: &[f64]) -> Result<f64>;
        /// R's sum() of doubles (long double).
        fn move_r_sum(x: &[f64]) -> f64;
        fn move_fit_gamma(x: &[f64]) -> Result<MoveGammaFit>;
        /// circular's mle.vonmises: [mu, kappa, se_mu, se_kappa].
        fn move_fit_vonmises(x: &[f64]) -> Result<Vec<f64>>;
        fn move_fit_exp(x: &[f64]) -> Result<f64>;
        /// [meanlog, sdlog]
        fn move_fit_lnorm(x: &[f64]) -> Result<Vec<f64>>;
        /// amt's random_numbers of a distribution ("gamma" shape, scale; "exp" rate; "lnorm"; "hnorm" sd; "unif"
        /// min, max; "vonmises" kappa, mu).
        fn move_random_numbers(rng: Pin<&mut RRng>, name: &str, params: &[f64], n: i64) -> Result<Vec<f64>>;
        /// amt's track_resample: each location's burst (1, 2...) or -1 when left out.
        fn move_amt_resample(t: &[f64], group: &[i64], rate: f64, tolerance: f64, start: i64) -> Result<Vec<i64>>;
        /// amt's control steps from (x1, y1): their ends and turn angles.
        #[allow(clippy::too_many_arguments)]
        fn move_amt_controls(
            x1: &[f64],
            y1: &[f64],
            x0: &[f64],
            y0: &[f64],
            angle: &[f64],
            sl: &[f64],
            ta: &[f64],
        ) -> Result<MoveAmtSteps>;
        /// suncalc's sun times at (lon, lat) on the day of `noon` (seconds since 1970).
        fn move_sun_times(lon: &[f64], lat: &[f64], noon: &[f64]) -> Result<MoveSun>;
        /// move2utils' v_phys_estimate of each mass (kg; mode 0 flying, 1 running, 2 swimming): the speeds (m/s),
        /// the interval's lower and upper bounds (m/s) and the speeds in km/h, each for all masses one after the other.
        fn move_v_phys(mass: &[f64], mode: i32, ci_level: f64) -> Result<Vec<f64>>;
        /// mt_flag_speed_cap with a hard cap (t in seconds, NaN: left out; jitter NaN: none).
        #[allow(clippy::too_many_arguments)]
        fn move_speed_cap(
            x: &[f64],
            y: &[f64],
            t: &[f64],
            track: &[i64],
            lonlat: bool,
            v_max: f64,
            jitter: f64,
            threads: i32,
        ) -> Result<MoveSpeedCap>;
        /// mt_thin_time on locations sorted by track and time (NaN last): 1 where kept.
        fn move_thin_time(
            t: &[f64],
            track: &[i64],
            interval: f64,
            tolerance: f64,
            closest: bool,
            threads: i32,
        ) -> Result<Vec<u8>>;
        /// mt_thin_distance from the step lengths (metres) in the order of the tracks: method 0 step, 1 interval.
        fn move_thin_distance(
            step: &[f64],
            track: &[i64],
            method: i32,
            distance: f64,
            tolerance: f64,
            closest: bool,
            threads: i32,
        ) -> Result<Vec<u8>>;
        /// The cells of each step (x1, y1) -> (x2, y2) on the raster with the extent xmin..xmax, ymin..ymax and
        /// nx x ny cells; round15: the coordinates go through R's 15 significant digits first (amt's paste0).
        #[allow(clippy::too_many_arguments)]
        fn move_along_cells(
            x1: &[f64],
            y1: &[f64],
            x2: &[f64],
            y2: &[f64],
            xmin: f64,
            xmax: f64,
            ymin: f64,
            ymax: f64,
            nx: i64,
            ny: i64,
            round15: bool,
            threads: i32,
        ) -> Result<MoveAlong>;
        /// Mean, min, max, ascent, descent and delta of a raster's values (row-major, as many as the cells) along
        /// each step: six numbers a step, one step after the other.
        fn move_along_stats(
            offsets: &[i64],
            cell: &[i64],
            rank: &[i64],
            values: &[f64],
            threads: i32,
        ) -> Result<Vec<f64>>;
        /// The neighbours of segments (x0, y0) -> (x1, y1) in the working CRS: those whose midpoints lie in GEOS'
        /// 120-gon buffer of each midpoint at `radius` (half the length), their azimuths and circular variances.
        fn move_corridor_neighbourhoods(
            x0: &[f64],
            y0: &[f64],
            x1: &[f64],
            y1: &[f64],
            radius: &[f64],
            threads: i32,
        ) -> Result<MoveNeighbours>;
        /// is_corridor: enough neighbours and a strict majority of candidates (0 / 1 each) among them.
        fn move_corridor_flags(
            offset: &[i64],
            index: &[i32],
            candidate: &[u8],
            min_segments: f64,
            threads: i32,
        ) -> Result<Vec<u8>>;
        /// move2utils' .emd_prep_ud: the cells of a UD (NaN: no data) inside the `mask_quantile` volume contour.
        fn move_ud_prepare(values: &[f64], mask_quantile: f64) -> Result<MoveUdCells>;
        /// .emd_sinkhorn between two sets of weighted cell centres (threshold NaN: none; gc: haversine).
        #[allow(clippy::too_many_arguments)]
        fn move_emd_sinkhorn(
            ax: &[f64],
            ay: &[f64],
            p: &[f64],
            bx: &[f64],
            by: &[f64],
            q: &[f64],
            gc: bool,
            threshold: f64,
            reg: f64,
            max_iter: i32,
            tol: f64,
            threads: i32,
        ) -> Result<f64>;
        /// emdist::emd (Rubner's exact solver) between two sets of weighted cell centres.
        fn move_emd_exact(
            ax: &[f64],
            ay: &[f64],
            p: &[f64],
            bx: &[f64],
            by: &[f64],
            q: &[f64],
            max_iter: i32,
        ) -> Result<MoveEmdExact>;
        // amt's home ranges: the numbers of R's chull, quantile, var, KernSmooth and the contour lines
        /// grDevices::chull: the 0-based indices of the hull's vertices in R's order.
        fn move_hr_chull(x: &[f64], y: &[f64]) -> Result<Vec<i64>>;
        /// R's quantile(x, probs), type 7.
        fn move_hr_quantile7(x: &[f64], probs: &[f64]) -> Result<Vec<f64>>;
        /// R's var() of a vector.
        fn move_hr_var(x: &[f64]) -> f64;
        /// R's colMeans() of one column.
        fn move_hr_colmean(x: &[f64]) -> f64;
        /// R's mean() of a vector.
        fn move_hr_mean(x: &[f64]) -> f64;
        /// R's x^y.
        fn move_hr_pow(x: f64, y: f64) -> f64;
        /// R's seq(a, b, length.out = m).
        fn move_hr_seq(a: f64, b: f64, m: i64) -> Result<Vec<f64>>;
        /// KernSmooth::bkde2D's fhat on m1 x m2 points over a1..b1 and a2..b2.
        #[allow(clippy::too_many_arguments)]
        fn move_hr_bkde2d(
            x: &[f64],
            y: &[f64],
            h1: f64,
            h2: f64,
            a1: f64,
            b1: f64,
            a2: f64,
            b2: f64,
            m1: i64,
            m2: i64,
        ) -> Result<MoveBkde>;
        /// KernSmooth::dpik (scalest 0 minim, 1 stdev, 2 iqr; kernel 0 normal, 1 box, 2 epanech, 3 biweight, 4 triweight).
        #[allow(clippy::too_many_arguments)]
        fn move_hr_dpik(
            x: &[f64],
            a: f64,
            b: f64,
            scalest: i32,
            level: i32,
            kernel: i32,
            canonical: bool,
            gridsize: i64,
            truncate: bool,
        ) -> Result<f64>;
        /// amt's lscv: the criterion at each bandwidth.
        fn move_hr_lscv(x: &[f64], y: &[f64], hs: &[f64], threads: i32) -> Result<Vec<f64>>;
        /// The area of a closed ring (x, y pairs) as GDAL's OGR gives it (sf::st_area).
        fn move_hr_ring_area(xy: &[f64]) -> f64;
        /// amt's hr_cud of the cells v.
        fn move_hr_cud(v: &[f64]) -> Vec<f64>;
        /// amt's vol_base of two UDs on one grid: 0 phr, 1 vi, 2 ba, 3 udoi, 4 hd.
        fn move_hr_vol_base(ui: &[f64], uj: &[f64], kind: i32) -> Result<f64>;
        /// hr_locoh's neighbours: type 0 k (nearest by FNN), 1 r (radius), 2 a (cumulative distance).
        fn move_hr_locoh_neighbours(
            x: &[f64],
            y: &[f64],
            kind: i32,
            d: f64,
            threads: i32,
        ) -> Result<MoveLocohNeighbours>;
        /// terra::as.contour at one level (R's contourLines) of nr x nc cells (rows from the top).
        #[allow(clippy::too_many_arguments)]
        fn move_hr_contour_lines(
            v: &[f64],
            nr: i64,
            nc: i64,
            xmin: f64,
            ymax: f64,
            dx: f64,
            dy: f64,
            level: f64,
        ) -> Result<MoveContour>;
        // the dynamic Brownian bridge (move2utils): the variances, the location error and the UD
        /// bm_variance_track_c: the motion variance (time_lag = diff of the minutes with a 0 at the end).
        fn move_dbbmm_variance(
            x: &[f64],
            y: &[f64],
            time_lag: &[f64],
            loc_err: &[f64],
            window_size: i32,
            margin: i32,
            threads: i32,
        ) -> Result<MoveDbbmmVariance>;
        /// bgb_var_break_track_c: the directional bridge's standard deviations (time_mins: the times in minutes).
        fn move_dbgb_variance(
            x: &[f64],
            y: &[f64],
            time_mins: &[f64],
            loc_err: &[f64],
            window_size: i32,
            margin: i32,
            threads: i32,
        ) -> Result<MoveDbgbVariance>;
        /// The 3D length of each step (x1, y1) -> (x2, y2) over a DEM of nx x ny cells (rows from the top, NaN no
        /// data; top left corner xmin, ymax; cells dx x dy): bilinear heights every `spacing` (<= 0: a quarter of the
        /// smaller side) along the segment (the library's tf.move.surface_distance).
        #[allow(clippy::too_many_arguments)]
        fn move_surface_distance(
            x1: &[f64],
            y1: &[f64],
            x2: &[f64],
            y2: &[f64],
            z: &[f64],
            nx: i64,
            ny: i64,
            xmin: f64,
            ymax: f64,
            dx: f64,
            dy: f64,
            spacing: f64,
            threads: i32,
        ) -> Result<Vec<f64>>;
        /// The energy landscape of a DEM (ny x nx, rows from the top, NaN no data) of square cells of `res` metres,
        /// as the R package enerscape 1.2.0 computes it (Berti et al. 2022; Pontzer 2016, Looney et al. 2019): the
        /// mean cost of walking onto each cell from its 4 or 8 neighbours, in J or kcal (the library's
        /// tf.cost.energy_landscape).
        #[allow(clippy::too_many_arguments)]
        fn cost_energy_landscape(
            dem: &[f64],
            ny: i64,
            nx: i64,
            mass: f64,
            res: f64,
            neigh: i32,
            human: bool,
            speed: f64,
            kcal: bool,
            threads: i32,
        ) -> Result<Vec<f64>>;
        /// survival's coxexact.fit on the rows of x (n x p, column-major), their cases (0 / 1) and strata (integer
        /// codes), in R's arithmetic (the library's tf.move.fit_issf).
        #[allow(clippy::too_many_arguments)]
        fn move_issf_fit(
            x: &[f64],
            n: i64,
            p: i64,
            status: &[u8],
            stratum: &[i32],
            iter_max: i32,
            eps: f64,
            toler_chol: f64,
            nocenter: bool,
        ) -> Result<MoveIssfFit>;
        /// survival's coxph.wtest: b' var^-1 b through the Cholesky factors (var k x k, column-major).
        fn move_issf_wald(var: &[f64], b: &[f64]) -> Result<f64>;
        /// R's log, exp, sin, cos, log1p and sqrt (sqrt1: of one number) of each value.
        fn move_issf_fn(name: &str, x: &[f64]) -> Result<Vec<f64>>;
        /// R's x^y.
        fn move_issf_pow(x: &[f64], y: &[f64]) -> Result<Vec<f64>>;
        /// R's sum() of doubles (long double).
        fn move_issf_sum(x: &[f64]) -> f64;
        /// R's pchisq(x, df, lower.tail).
        fn move_issf_pchisq(x: &[f64], df: f64, lower_tail: bool) -> Vec<f64>;
        /// R's qnorm(p).
        fn move_issf_qnorm(p: f64) -> f64;
        /// One cycle of amt's redistribution_kernel (continuous space) from R's generator `rng`, which it leaves where
        /// the next cycles go on (the library's move_sim_kernel).
        fn move_sim_kernel(
            rng: Pin<&mut RRng>,
            x0: f64,
            y0: f64,
            ta0: f64,
            n_sample: i64,
            spec: &MoveSimSpec,
        ) -> Result<MoveSimKernel>;
        /// amt's simulate_path: n_steps cycles of one draw, each from the step before (the library's move_sim_path).
        fn move_sim_path(
            rng: Pin<&mut RRng>,
            x0: f64,
            y0: f64,
            ta0: f64,
            n_steps: i64,
            spec: &MoveSimSpec,
        ) -> Result<MoveSimPath>;
        /// The missing values of a location error filled (how 0 median, 1 mean, 2 zero, 3 approx).
        fn move_impute_loc_err(e: &[f64], how: i32) -> MoveImputed;
        /// ud_grid_probe: 8 numbers, the envelope of the kernel windows (min x, max x, min y, max y) and the extreme
        /// cell indices they reach (min xStart, max xEnd, max yEnd, min yStart). model 0 dBBMM (s1 the variance), 1
        /// dBGB (s1, s2 the standard deviations); the grid vectors are the cell centres, ascending.
        #[allow(clippy::too_many_arguments)]
        fn move_ud_probe(
            model: i32,
            x: &[f64],
            y: &[f64],
            s1: &[f64],
            s2: &[f64],
            t: &[f64],
            le: &[f64],
            interest: &[u8],
            xgrid: &[f64],
            ygrid: &[f64],
            time_step: f64,
            ext: f64,
        ) -> Result<Vec<f64>>;
        /// The UD of one track (dbbmm2_omp or bgb_omp, then R's normalisation): rows from the top, summing to 1.
        #[allow(clippy::too_many_arguments)]
        fn move_ud_cells(
            model: i32,
            x: &[f64],
            y: &[f64],
            s1: &[f64],
            s2: &[f64],
            t: &[f64],
            le: &[f64],
            interest: &[u8],
            xgrid: &[f64],
            ygrid: &[f64],
            time_step: f64,
            ext: f64,
            threads: i32,
        ) -> Result<Vec<f64>>;
        /// ud_volume of one layer in raster order: the cumulative probability from the largest cell down.
        fn move_ud_volume(v: &[f64]) -> Vec<f64>;
    }
}

pub use ffi::{
    CarsOut, CluesOut, ClumondoNbIn, ClumondoSettingsIn, ClumondoYearOut, FuturesClimateIn, FuturesIn, FuturesOut,
    GlmFit, MolusceChange, MolusceFactor, MolusceForecastOut, MolusceStepOut, NbRule, ObservedPatches, OrderedOut,
    PatchOut, PatchSpec, SimilarityOut, WoeWeights,
};

/// The threads Terraflux uses: never every core of the machine (a quarter of them left free).
pub mod threads {
    use std::sync::Once;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static INIT: Once = Once::new();
    static THREADS: AtomicUsize = AtomicUsize::new(0);

    /// The cores of the machine.
    pub fn cores() -> usize {
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
    }

    /// The most threads Terraflux may use: a quarter of the cores left free, at least one (20 cores: 15; 8: 6;
    /// 4: 3; 2: 1; one on a machine of one). Every tool, run and view of Terraflux stays within it: the person
    /// works on the same machine.
    pub fn most() -> usize {
        let n = cores();
        n.saturating_sub((n / 4).max(1)).max(1)
    }

    /// `n` threads asked for (by a setting, a node, a command), within [`most`].
    pub fn capped(n: usize) -> usize {
        n.clamp(1, most())
    }

    /// The threads by default: `TERRAFLUX_THREADS`, else [`most`]; never more than [`most`].
    pub fn default_threads() -> usize {
        std::env::var("TERRAFLUX_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or_else(most).clamp(1, most())
    }

    /// Set the threads once for the process (later calls do nothing): the kernels' OpenMP threads and the
    /// pool of parallel tasks, whose threads run the kernels with one thread each (no more threads than
    /// asked in all). Returns the threads in use.
    pub fn init(n: Option<usize>) -> usize {
        INIT.call_once(|| {
            let n = n.unwrap_or_else(default_threads).clamp(1, most());
            // SAFETY: before any other thread of ours runs
            unsafe { std::env::set_var("OMP_NUM_THREADS", n.to_string()) };
            crate::ffi::set_threads(n as i32);
            let _ = rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .start_handler(|_| crate::ffi::set_threads(1))
                .build_global();
            THREADS.store(n, Ordering::Relaxed);
        });
        THREADS.load(Ordering::Relaxed)
    }

    /// The threads in use (setting them by default first).
    pub fn ensure() -> usize {
        init(None)
    }

    /// The kernels' threads for the calling thread (a worker sharing the machine with others).
    pub fn set_kernel_threads(n: usize) {
        crate::ffi::set_threads(n.clamp(1, most()) as i32);
    }

    /// The kernels' threads of the calling thread (OpenMP's).
    pub fn current() -> usize {
        crate::ffi::max_threads().max(1) as usize
    }

    /// The kernels' threads for a thread that runs a model (the application's and the command line's run in a
    /// thread of their own, whose OpenMP threads are not the process's): the threads in use, or one in a worker of
    /// the pool of parallel tasks. Returns them.
    pub fn for_this_thread() -> usize {
        let n = if rayon::current_thread_index().is_some() { 1 } else { ensure() };
        set_kernel_threads(n);
        n
    }
}

/// numpy's legacy generator after `numpy.random.seed(seed)` (MOLUSCE's).
pub struct NumpyRng(cxx::UniquePtr<ffi::NumpyRandomState>);

impl NumpyRng {
    pub fn new(seed: u32) -> Self {
        NumpyRng(ffi::numpy_rng_new(seed))
    }

    /// `random_sample(n)`: numbers in [0, 1).
    pub fn random_sample(&mut self, n: usize) -> Vec<f64> {
        ffi::numpy_rng_random_sample(self.0.pin_mut(), n)
    }

    pub fn pin_mut(&mut self) -> std::pin::Pin<&mut ffi::NumpyRandomState> {
        self.0.pin_mut()
    }
}

// SAFETY: the generator is plain state, used by one thread at a time (behind a lock)
unsafe impl Send for NumpyRng {}

/// R's generator after `set.seed(seed)`.
pub struct RRng(cxx::UniquePtr<ffi::RRng>);

impl RRng {
    pub fn new(seed: i32) -> Self {
        RRng(ffi::rrng_new(seed))
    }

    /// `unif_rand()`: a number in (0, 1).
    pub fn unif_rand(&mut self) -> f64 {
        ffi::rrng_unif_rand(self.0.pin_mut())
    }

    /// `runif(n)`.
    pub fn runif(&mut self, n: usize) -> Vec<f64> {
        ffi::rrng_runif(self.0.pin_mut(), n)
    }

    pub fn pin_mut(&mut self) -> std::pin::Pin<&mut ffi::RRng> {
        self.0.pin_mut()
    }
}

// the generator is used by one thread at a time
unsafe impl Send for RRng {}

/// An error raised by a kernel (its message).
pub type Error = cxx::Exception;

/// The index of two merged nodes against others (link_recalculate): (node 1, node 2, the new node, the nodes to
/// check) to a value per node to check.
pub struct ClusterRecalc(pub Box<Recalculate>);

/// (node 1, node 2, the new node, the nodes to check) to a value per node to check.
pub type Recalculate = dyn FnMut(&str, &str, &str, &[String]) -> Vec<f64>;

/// What a solve is told as it goes: the best solution's objective, the bound, the gap (NaN while there are none)
/// and the seconds; false stops it.
pub struct SolveWatch(pub Box<dyn FnMut(f64, f64, f64, f64) -> bool>);

fn solve_watch(w: &mut SolveWatch, best: f64, bound: f64, gap: f64, seconds: f64) -> bool {
    (w.0)(best, bound, gap, seconds)
}

// cxx passes the checks as a Vec
#[allow(clippy::ptr_arg)]
fn bio_recalculate(r: &mut ClusterRecalc, a: &str, b: &str, new_name: &str, checks: &Vec<String>) -> Vec<f64> {
    (r.0)(a, b, new_name, checks)
}
