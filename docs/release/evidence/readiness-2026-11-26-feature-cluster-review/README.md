# Evidence — review theo cụm 2026-11-26

Nguồn sản phẩm: `fcc8f3605e4d0cf173d660bc79707ef683fae0ca`. Báo cáo chính: [2026-11-26-feature-cluster-review.md](../../2026-11-26-feature-cluster-review.md).

## Nội dung

- `tests.log`, `clippy.log`, `fmt.log`, `ui-rules.log`: output nguyên bản của các gate trong báo cáo.
- `provider_repro.rs/.log`: QueryService trên SQLite memory; PostgreSQL array decoder và lần kiểm tra readonly đầu. Lần này writer sau set_config vẫn bị chặn do chưa bảo đảm pool reuse; không dùng log này để khẳng định bypass readonly.
- `provider_repro_b.rs/.log`: lặp kiểm tra PostgreSQL, có nhường runtime 100 ms để connection hoàn tất return vào pool; `current_setting` và writer/count xác nhận bypass.
- `service_repro.rs/.log`: PostgreSQL QueryService Run-all và lưu/đọc plaintext credential giả qua SQLiteMetaStore thật.
- `json_history_repro.rs/.log`: JSON parameter qua connector thật; kiểm tra redactor bằng chuỗi giả.
- `editor_stale_repro.rs/.log`: trích nguyên `escape_delimited_field_with`, `word_at`, `find_token_ci`, `format_whole_document` từ source reviewed. Dùng `QueryDocument`/formatter/core guard từ library thật; `close_completion` giữ nguyên body một dòng. Không mô phỏng GUI hay clipboard OS.
- `changed-files.tsv`, `commits.txt`: inventory diff/commit được review.
- `open-prs.json`: snapshot `[]`; không có PR mở lúc kiểm tra.
- `compile-manifest.json`: exact `--extern` library và compiler đã dùng. Có hai Tokio build trong cache; harness phải dùng Tokio cùng crate identity với infrastructure. Build dùng Tokio sai đã báo “no reactor running”; bản cuối trong bundle dùng identity đúng và chạy exit 0. Không tính lần failed harness setup đó là lỗi sản phẩm.

Các `.rs` là harness của evidence, không được thêm vào product/test Cargo targets. Chúng in hành vi lỗi và tự exit 0 khi chạy xong; exit 0 không phải assertion rằng sản phẩm đúng.

## Chạy lại

Cần cùng checkout reviewed, compiler 1.95.0, PostgreSQL tools và library artifacts của `cargo test --workspace --locked`. Không chạy các harness provider với database người dùng: chúng tạo role/table/function tên cố định trên fixture PostgreSQL loopback :55439. Không truyền production credential. Mọi chuỗi `fake_*` là dữ liệu giả của test.

Tạo cluster mới riêng, chưa có role/table cùng tên, bằng shell:

```sh
review_cluster="$(mktemp -d /tmp/db-pro-review-cluster.XXXXXX)"
initdb -D "$review_cluster" -A trust -U reviewer --no-locale -E UTF8
pg_ctl -D "$review_cluster" -l "$review_cluster/server.log" -o "-h 127.0.0.1 -p 55439" -w start
```

Chạy script Python sau từ repo root để compile/chạy các harness theo đúng thứ tự. Library paths trong manifest là của phiên review; nếu rebuild tạo crate hash khác, cần cập nhật manifest cho đúng artifacts/Tokio identity, không dùng nhầm thư viện từ SHA khác.

```python
from pathlib import Path
import json, subprocess, tempfile

review_bundle = Path("docs/release/evidence/readiness-2026-11-26-feature-cluster-review")
review_manifest = json.loads((review_bundle / "compile-manifest.json").read_text())
review_bins = Path(tempfile.mkdtemp(prefix="db-pro-review-bins-"))
for review_name in ["provider_repro", "provider_repro_b", "service_repro", "json_history_repro", "editor_stale_repro"]:
    review_cmd = ["rustc", "--edition=2021", str(review_bundle / (review_name + ".rs")),
                  "-L", "dependency=" + review_manifest["dependency_dir"],
                  "-o", str(review_bins / review_name)]
    review_names = ["db_pro_core", "db_pro_ui"] if review_name == "editor_stale_repro" else ["db_pro_core", "db_pro_infrastructure", "tokio"]
    for review_lib in review_names:
        review_cmd += ["--extern", review_lib + "=" + review_manifest["externs"][review_lib]]
    subprocess.run(review_cmd, check=True)
    subprocess.run([str(review_bins / review_name)], check=True)
```

Sau cùng dừng đúng cluster vừa tạo:

```sh
pg_ctl -D "$review_cluster" -m fast -w stop
```

Cluster phiên review gốc ở `/tmp/db-pro-review-20261126/pgdata` được dừng sau khi thu evidence. Binary/cluster không commit; chỉ giữ source/log để tái lập. Không có GUI screenshot, không phải bằng chứng release qualification matrix đầy đủ.
