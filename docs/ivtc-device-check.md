# IVTC の実機確認

DMO の IVTC を MPC-HC で確認する手順と結果。設計は `docs/ivtc-design-options.md` にある。

記法: [報告] はユーザーの実機での報告、[仮説] は未検証の推測、[未確認] は未調査事項。

## 設定

| 環境変数 | 値 | 動作 |
| --- | --- | --- |
| `PLAYBACK_IVTC` | `1` | IVTC を有効にする。出力メディアタイプはプログレッシブ、24000/1001 にする |
| (未設定) | | パススルー |

環境変数は DMO の生成時に読むため、MPC-HC は設定したシェルから起動する。`PLAYBACK_IVTC_DELAY` はパススルーでだけ有効になる。

## 手順

1. `cargo xtask reinstall` で DMO を登録し直す。
2. `cargo xtask trace-on` でトレースを有効にし、`%PUBLIC%\PlaybackIVTC\trace.log` を削除する。
3. MPC-HC の外部フィルターで `PlaybackIVTC DMO` を優先して使う設定にする。
4. 次のように起動して再生する。

    ```powershell
    $env:PLAYBACK_IVTC = "1"
    & "<mpc-hc の実行ファイル>" "<素材.m2ts>"
    ```

5. 本編、CM をまたぐ区間、OP / ED、シークを確認する。
6. 速度の測定後は `cargo xtask trace-off` でトレースを止めて、もう一度再生する。

## 確認する項目

- 本編で縞が出ず、動きが等間隔に見える。
- A/V がずれない。IVTC は最大 35 フレーム (約 1.2 秒) を保持する。この遅れで再生できるかは [未確認]。
- コマ落ちや停止がない。出力は一度に最大 4 枚まとめて出る。
- `trace.log` の `push took` が 33000 us 未満である。
- `trace.log` の `SetInputType` の `interlace=` と `field1First=` を記録する。初版は TFF に固定している。`field1First=Some(false)` の素材を TFF としてよいかは [仮説] で、逆なら動きのある場面の半分近くに縞が残る。
- 色に縞やにじみが出ない。合成は、色差もフィールドごとに 1 行おきに並ぶ前提である。
- シーク、停止、次のファイルの再生で、落ちたり固まったりしない。

縞やカクつきが出た場面は、同じ素材を `ivtc-cli dump` で CSV にすると、判定を再現できる (`docs/ivtc-cli-dump.md`)。

## これまでの実機の結果

固定位相の間引きの試作 (削除済み) で、2026-12-08 時点に素材 1 本で得た結果。

- [報告] DMO Wrapper と EVR は、書き換えた出力メディアタイプを受け入れ、統計表示のフレームレートは約 23.976 になった。
- [報告] 数分の再生で A/V はずれなかった。この試作はフレームを保持していない。
- [報告] 入力は `interlace=0x81 field1First=Some(false)` だった。
