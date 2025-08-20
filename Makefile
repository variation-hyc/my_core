DOCKER_TAG ?= my_rcore:latest
CONTAINER_NAME = my_rcore
.PHONY: docker build_docker

build_docker: 
	docker build -t ${DOCKER_TAG} --target build .

start:
	# 在这里增加了 -v ${HOME}/.gitconfig:/root/.gitconfig 的挂载
	docker run -d -it \
		-v ${PWD}:/mnt \
		-v ${HOME}/.gitconfig:/root/.gitconfig \
		-w /mnt --name ${CONTAINER_NAME} ${DOCKER_TAG} bash
	
exec:
	docker exec -it ${CONTAINER_NAME} bash

stop:
	docker stop ${CONTAINER_NAME} 
	docker rm ${CONTAINER_NAME}

docker: start exec

fmt:
	cd os ; cargo fmt;  cd ..