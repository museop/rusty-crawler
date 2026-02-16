# Rusty Crawler

**Rusty Crawler**는 Rust로 작성된 고성능, 비동기 멀티스레드 웹 크롤러입니다.
Tokio 런타임을 기반으로 하여 수많은 페이지를 동시에 효율적으로 수집하며, `robots.txt` 준수 및 중단 시점부터 다시 시작할 수 있는 상태 저장(Resume) 기능을 갖추고 있습니다.

![Rust](https://img.shields.io/badge/rust-v1.70+-orange.svg)
![License](https://img.shields.io/badge/license-MIT-green.svg)

## 주요 기능 (Key Features)

* **비동기 멀티스레딩 (Async Multithreading):** `Tokio`와 `mpsc` 채널을 사용하여 수십 개의 페이지를 동시에 크롤링합니다.
* **Robots.txt 준수:** 구글의 `robotstxt` 파서를 사용하여 타겟 사이트의 크롤링 규약을 자동으로 확인하고 준수합니다.
* **상태 저장 및 이어하기 (Checkpoint & Resume):**
    * 크롤링 중 `Ctrl+C`로 종료하거나 오류가 발생해도, 현재 진행 상황(큐, 방문 기록)을 `crawler_state.json`에 저장합니다.
    * 재실행 시 자동으로 저장된 시점부터 크롤링을 재개합니다.
* **데이터 추출:** 페이지의 `Title`, `Meta Description`을 추출하여 **JSON Lines (.jsonl)** 형식으로 실시간 저장합니다.
* **중복 방지:** `HashSet`을 사용하여 이미 방문한 URL의 재방문을 방지합니다.

## 시작하기 (Getting Started)

```sh
cargo run
```

결과물 예시 (Output):
- 크롤링이 진행되면 프로젝트 루트에 두 개의 파일이 생성됩니다.
- `crawled_data.jsonl`: 수집된 실제 데이터 (JSON Lines 포맷)

```json lines
{"url":"[https://www.rust-lang.org/](https://www.rust-lang.org/)","title":"Rust Programming Language","description":"A language empowering everyone to build reliable and efficient software."}
{"url":"[https://www.rust-lang.org/learn](https://www.rust-lang.org/learn)","title":"Learn Rust","description":"Learn to use Rust..."}
```
- `crawler_state.json`: 중단 시 복구를 위한 임시 파일 (완료 시 자동 삭제됨)

## License
This project is licensed under the MIT License.
