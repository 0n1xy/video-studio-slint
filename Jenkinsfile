// Build bản cập nhật Windows trên VPS Linux, ký, rồi đặt vào thư mục web. Cách cài: ci/README.md
pipeline {
    agent {
        dockerfile {
            dir 'ci'
            args '-v /srv/vs/video-studio:/publish'
        }
    }
    options { disableConcurrentBuilds() }
    parameters { string(name: 'NOTES', defaultValue: '', description: 'Ghi chú của bản này') }
    environment {
        HOME = "${env.WORKSPACE}"
        TARGET = 'x86_64-pc-windows-gnu'
    }
    stages {
        stage('Build và ký') {
            steps {
                sh 'rm -rf ban-cap-nhat'
                withCredentials([file(credentialsId: 'vs-khoa-ky', variable: 'KEY_FILE')]) {
                    sh 'pwsh -NoProfile -File installer/phat-hanh.ps1 -Target "$TARGET" -KeyFile "$KEY_FILE" -Notes "${NOTES:-}"'
                }
            }
        }
        stage('Kiểm tra exe') {
            steps {
                // máy người dùng không có DLL của mingw: exe đòi chúng thì không mở được
                sh '''
                    x86_64-w64-mingw32-objdump -p ban-cap-nhat/*.exe > dll.txt
                    grep "DLL Name" dll.txt
                    if grep -Ei "DLL Name: (libgcc|libwinpthread|libstdc)" dll.txt; then exit 1; fi
                '''
            }
        }
        stage('Đăng') {
            steps {
                // exe trước, latest.json sau cùng và đổi tên một phát để app không đọc phải file dở
                sh '''
                    cp ban-cap-nhat/*.exe /publish/
                    cp ban-cap-nhat/latest.json /publish/latest.json.tmp
                    mv /publish/latest.json.tmp /publish/latest.json
                '''
                archiveArtifacts 'ban-cap-nhat/*'
            }
        }
    }
}
